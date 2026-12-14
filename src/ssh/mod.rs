//! One task per host: connects, collects metrics and containers, follows
//! logs and reconnects with exponential backoff. Talks to the UI only
//! through channels.

pub mod auth;
pub mod client;
pub mod collectors;

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures::FutureExt;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::config::HostConfig;
use crate::events::{AppEvent, HostCommand, LogTarget};
use crate::state::HostStatus;
use crate::t;
use auth::Credential;
use client::{KeyError, SshClient, SshError};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const EXEC_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BACKOFF: Duration = Duration::from_secs(60);

pub type Credentials = Result<Arc<[Credential]>, KeyError>;

/// Runs until the UI closes the channels (app closing). A bug (panic) in
/// one host becomes a `Failed` status for that host only; `r` restarts it.
pub async fn run_host(
    id: usize,
    cfg: HostConfig,
    creds: Credentials,
    tx: mpsc::Sender<AppEvent>,
    mut cmds: mpsc::Receiver<HostCommand>,
) {
    loop {
        let run = AssertUnwindSafe(host_loop(id, &cfg, &creds, &tx, &mut cmds));
        let Err(panic) = run.catch_unwind().await else {
            return;
        };
        let detail = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let reason = t!(
            format!("internal error (please report it): {detail}"),
            format!("erro interno (por favor, reporte): {detail}"),
            format!("error interno (por favor, repórtalo): {detail}"),
        );
        let status = HostStatus::Failed { reason };
        if tx
            .send(AppEvent::Status { host: id, status })
            .await
            .is_err()
        {
            return;
        }
        if !wait_retry(&mut cmds, &mut None).await {
            return;
        }
    }
}

/// Waits for `r`. `false` if the app is closing.
async fn wait_retry(
    cmds: &mut mpsc::Receiver<HostCommand>,
    follow: &mut Option<LogTarget>,
) -> bool {
    loop {
        match cmds.recv().await {
            Some(HostCommand::Retry) => return true,
            Some(HostCommand::FollowLogs(f)) => *follow = f,
            None => return false,
        }
    }
}

async fn host_loop(
    id: usize,
    cfg: &HostConfig,
    creds: &Credentials,
    tx: &mpsc::Sender<AppEvent>,
    cmds: &mut mpsc::Receiver<HostCommand>,
) {
    let mut attempt: u32 = 0;
    // The followed container survives reconnections.
    let mut follow: Option<LogTarget> = None;
    loop {
        let status = |status| AppEvent::Status { host: id, status };
        if tx.send(status(HostStatus::Connecting)).await.is_err() {
            return;
        }
        let result = match creds {
            Ok(creds) => session(id, cfg, creds, tx, cmds, &mut follow, &mut attempt).await,
            Err(e) => Err(SshError::Key(e.clone()).into()),
        };
        let err = match result {
            Ok(()) => return,
            Err(e) => e,
        };
        let permanent = err
            .downcast_ref::<SshError>()
            .is_some_and(SshError::is_permanent);
        if permanent {
            let failed = HostStatus::Failed {
                reason: format!("{err:#}"),
            };
            if tx.send(status(failed)).await.is_err() {
                return;
            }
            // Only tries again when the user asks (key r).
            if !wait_retry(cmds, &mut follow).await {
                return;
            }
            attempt = 0;
            continue;
        }
        attempt += 1;
        let delay = backoff(attempt);
        let reconnecting = HostStatus::Reconnecting {
            attempt,
            retry_at: Instant::now() + delay,
            reason: format!("{err:#}"),
        };
        if tx.send(status(reconnecting)).await.is_err() {
            return;
        }
        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                cmd = cmds.recv() => match cmd {
                    Some(HostCommand::FollowLogs(f)) => follow = f,
                    Some(HostCommand::Retry) => break,
                    None => return,
                },
            }
        }
    }
}

/// 2, 4, 8... up to 60 seconds.
fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(1u64 << attempt.min(6)).min(MAX_BACKOFF)
}

/// One SSH session. `Ok` only when the app is closing; error = reconnect.
async fn session(
    id: usize,
    cfg: &HostConfig,
    creds: &[Credential],
    tx: &mpsc::Sender<AppEvent>,
    cmds: &mut mpsc::Receiver<HostCommand>,
    follow: &mut Option<LogTarget>,
    attempt: &mut u32,
) -> Result<()> {
    let client = Arc::new(SshClient::connect(cfg, creds).await?);
    *attempt = 0;
    if tx
        .send(AppEvent::Status {
            host: id,
            status: HostStatus::Connected,
        })
        .await
        .is_err()
    {
        return Ok(());
    }

    // JoinSet aborts the log task when the session ends.
    let mut logs = JoinSet::new();
    if let Some(target) = follow.clone() {
        logs.spawn(follow_logs(client.clone(), tx.clone(), target));
    }

    let command = collectors::snapshot_command();
    let mut prev_cpu = None;
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let out = tokio::time::timeout(EXEC_TIMEOUT, client.exec(&command))
                    .await
                    .context(t!("the server stopped responding", "o servidor parou de responder", "el servidor dejó de responder"))??;
                let snap = collectors::parse_snapshot(&out, prev_cpu);
                prev_cpu = snap.cpu;
                let event = AppEvent::Snapshot { host: id, metrics: snap.metrics, containers: snap.containers };
                if tx.send(event).await.is_err() {
                    return Ok(());
                }
            }
            cmd = cmds.recv() => match cmd {
                Some(HostCommand::FollowLogs(f)) => {
                    logs.abort_all();
                    *follow = f;
                    if let Some(target) = follow.clone() {
                        logs.spawn(follow_logs(client.clone(), tx.clone(), target));
                    }
                }
                Some(HostCommand::Retry) => {}
                None => return Ok(()),
            },
        }
    }
}

async fn follow_logs(client: Arc<SshClient>, tx: mpsc::Sender<AppEvent>, target: LogTarget) {
    let stream = target.stream;
    let send = |line: String| {
        let tx = tx.clone();
        async move { tx.send(AppEvent::Log { stream, line }).await.is_ok() }
    };
    let Some(cmd) = collectors::logs_command(&target.container) else {
        let name = &target.container;
        send(t!(
            format!("[vps-tui] invalid container name: {name:?}"),
            format!("[vps-tui] nome de container inválido: {name:?}"),
            format!("[vps-tui] nombre de contenedor inválido: {name:?}"),
        ))
        .await;
        return;
    };
    let end = match client.stream_lines(&cmd, &send).await {
        Ok(()) => t!(
            "[vps-tui] the container stopped sending logs",
            "[vps-tui] o container parou de enviar logs",
            "[vps-tui] el contenedor dejó de enviar logs",
        )
        .to_string(),
        Err(e) => t!(
            format!("[vps-tui] logs interrupted: {e}"),
            format!("[vps-tui] logs interrompidos: {e}"),
            format!("[vps-tui] logs interrumpidos: {e}"),
        ),
    };
    send(end).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(3), Duration::from_secs(8));
        assert_eq!(backoff(50), MAX_BACKOFF);
    }

    #[test]
    fn only_errors_retrying_cant_fix_wait_for_the_user() {
        let unknown = SshError::UnknownHostKey {
            host: "h".into(),
            port: 22,
        };
        assert!(unknown.is_permanent());
        assert!(SshError::HostKeyChanged { line: 1 }.is_permanent());
        assert!(SshError::AuthRejected.is_permanent());
        // A broken ~/.ssh/known_hosts doesn't fix itself: retrying would only
        // keep opening connections to the server.
        assert!(SshError::Keys(russh::keys::Error::CouldNotReadKey).is_permanent());
        assert!(!SshError::Timeout.is_permanent());
    }
}
