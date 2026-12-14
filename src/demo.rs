//! `vps-tui --demo`: fictional servers and logs, no SSH. For trying the
//! interface and for the README screenshots without exposing real servers.
//! Speaks the same channel protocol as `ssh::run_host`.

use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::config::{Config, HostConfig};
use crate::events::{AppEvent, HostCommand, LogTarget};
use crate::state::{Container, HostStatus, Metrics};

struct DemoHost {
    name: &'static str,
    cpu: f64,
    mem: f64,
    disk: f64,
    uptime_days: u64,
    containers: &'static [(&'static str, &'static str, &'static str, &'static str)],
    /// `Some`: this host is offline, with this reason.
    offline: Option<&'static str>,
}

const HOSTS: [DemoHost; 4] = [
    DemoHost {
        name: "web-prod",
        cpu: 23.0,
        mem: 61.0,
        disk: 48.0,
        uptime_days: 41,
        containers: &[
            ("nginx", "nginx:1.27-alpine", "running", "Up 3 weeks"),
            ("api", "ghcr.io/acme/api:2.14.0", "running", "Up 2 days"),
            (
                "worker",
                "ghcr.io/acme/worker:2.14.0",
                "running",
                "Up 2 days",
            ),
            ("redis", "redis:7.4", "running", "Up 3 weeks"),
            (
                "migrations",
                "ghcr.io/acme/api:2.14.0",
                "exited",
                "Exited (0) 2 days ago",
            ),
        ],
        offline: None,
    },
    DemoHost {
        name: "db-primary",
        cpu: 41.0,
        mem: 82.0,
        disk: 77.0,
        uptime_days: 118,
        containers: &[
            ("postgres", "postgres:17", "running", "Up 4 months"),
            (
                "pgbouncer",
                "edoburu/pgbouncer:1.23",
                "running",
                "Up 4 months",
            ),
            (
                "backup",
                "ghcr.io/acme/backup:1.3",
                "restarting",
                "Restarting (1) 5 seconds ago",
            ),
        ],
        offline: None,
    },
    DemoHost {
        name: "worker-eu",
        cpu: 93.0,
        mem: 47.0,
        disk: 91.0,
        uptime_days: 6,
        containers: &[
            ("queue", "rabbitmq:4-management", "running", "Up 6 days"),
            (
                "render",
                "ghcr.io/acme/render:0.9.1",
                "running",
                "Up 6 days",
            ),
        ],
        offline: None,
    },
    DemoHost {
        name: "staging",
        cpu: 0.0,
        mem: 0.0,
        disk: 0.0,
        uptime_days: 0,
        containers: &[],
        offline: Some("Connection refused (os error 111)"),
    },
];

pub fn config() -> Config {
    Config {
        language: None,
        hosts: HOSTS
            .iter()
            .map(|h| HostConfig {
                name: h.name.into(),
                host: "demo".into(),
                port: 22,
                user: "demo".into(),
                key_path: None,
            })
            .collect(),
    }
}

/// The first status of a demo host.
pub fn status(id: usize) -> HostStatus {
    match HOSTS[id].offline {
        Some(reason) => HostStatus::Reconnecting {
            attempt: 3,
            retry_at: Instant::now() + Duration::from_secs(42),
            reason: reason.into(),
        },
        None => HostStatus::Connected,
    }
}

/// One reading of a demo host, with a little noise so the numbers move.
pub fn snapshot(id: usize, rng: &mut Rng) -> AppEvent {
    let h = &HOSTS[id];
    let mut jitter = |v: f64| (v + rng.range(-4.0, 4.0)).clamp(0.0, 100.0);
    let total_kb = 8 * 1024 * 1024;
    let metrics = Metrics {
        cpu_pct: Some(jitter(h.cpu)),
        mem_used_kb: (total_kb as f64 * jitter(h.mem) / 100.0) as u64,
        mem_total_kb: total_kb,
        disk_used_pct: Some(h.disk),
        load: [h.cpu / 25.0, h.cpu / 28.0, h.cpu / 30.0],
        uptime_secs: h.uptime_days * 86_400 + 3 * 3600 + 17 * 60,
    };
    let containers = h
        .containers
        .iter()
        .map(|(name, image, state, status)| Container {
            name: (*name).into(),
            image: (*image).into(),
            state: (*state).into(),
            status: (*status).into(),
        })
        .collect();
    AppEvent::Snapshot {
        host: id,
        metrics,
        containers: Some(containers),
    }
}

pub async fn run_host(
    id: usize,
    tx: mpsc::Sender<AppEvent>,
    mut cmds: mpsc::Receiver<HostCommand>,
) {
    let mut rng = Rng::new(id);
    let status = status(id);
    let offline = !matches!(status, HostStatus::Connected);
    if tx
        .send(AppEvent::Status { host: id, status })
        .await
        .is_err()
    {
        return;
    }
    if offline {
        // Stays offline; only waits for the app to close.
        while cmds.recv().await.is_some() {}
        return;
    }
    let mut follow: Option<LogTarget> = None;
    let mut lines = 0;
    let mut snapshot_tick = tokio::time::interval(Duration::from_secs(2));
    let mut log_tick = tokio::time::interval(Duration::from_millis(350));
    loop {
        tokio::select! {
            _ = snapshot_tick.tick() => {
                if tx.send(snapshot(id, &mut rng)).await.is_err() {
                    return;
                }
            }
            _ = log_tick.tick(), if follow.is_some() => {
                let stream = follow.as_ref().map_or(0, |f| f.stream);
                lines += 1;
                let line = log_line(lines, &mut rng);
                if tx.send(AppEvent::Log { stream, line }).await.is_err() {
                    return;
                }
            }
            cmd = cmds.recv() => match cmd {
                Some(HostCommand::FollowLogs(f)) => follow = f,
                Some(HostCommand::Retry) => {}
                None => return,
            },
        }
    }
}

/// A plausible web app log line, with ANSI colors like real apps print.
/// `n`: line number, so the timestamps go forward.
pub fn log_line(n: u64, rng: &mut Rng) -> String {
    const PATHS: [&str; 6] = [
        "/api/orders",
        "/api/users/me",
        "/api/products?page=2",
        "/healthz",
        "/api/cart",
        "/login",
    ];
    let path = PATHS[rng.below(PATHS.len())];
    let ms = rng.range(3.0, 180.0) as u32;
    let secs = 14 * 3600 + 2 * 60 + n * 3 / 2;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let ts = format!("\x1b[90m2026-12-14T{h:02}:{m:02}:{s:02}Z\x1b[0m");
    match rng.below(20) {
        0 => format!(
            "{ts} \x1b[31mERROR\x1b[0m db: connection pool timeout after 5000ms (path={path})"
        ),
        1 | 2 => format!(
            "{ts} \x1b[33mWARN \x1b[0m slow request {path} took {}ms",
            ms * 9
        ),
        _ => format!("{ts} \x1b[32mINFO \x1b[0m GET {path} 200 {ms}ms"),
    }
}

/// xorshift64: enough randomness for fake data, no dependency.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: usize) -> Self {
        Self(0x9E37_79B9_7F4A_7C15 ^ (seed as u64 + 1))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (self.next() % 10_000) as f64 / 10_000.0 * (hi - lo)
    }
}
