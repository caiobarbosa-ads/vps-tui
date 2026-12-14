//! `vps-tui --check`: connects to each host once, reads the metrics and
//! prints a text report. Tests the configuration without the interface.

use std::time::Duration;

use futures::future::join_all;

use crate::config::{Config, HostConfig};
use crate::ssh::client::{SshClient, SshError};
use crate::ssh::collectors::{parse_snapshot, snapshot_command};
use crate::ssh::Credentials;
use crate::t;

/// `true` if every host answered.
pub async fn run(cfg: &Config, creds: &[Credentials]) -> bool {
    let results = join_all(cfg.hosts.iter().zip(creds).map(|(h, c)| check_host(h, c))).await;
    let width = cfg
        .hosts
        .iter()
        .map(|h| h.name.chars().count())
        .max()
        .unwrap_or(0);
    let mut all_ok = true;
    for (host, result) in cfg.hosts.iter().zip(results) {
        match result {
            Ok(summary) => println!("✔ {:width$}  {summary}", host.name),
            Err(e) => {
                all_ok = false;
                println!("✖ {:width$}  {e:#}", host.name);
            }
        }
    }
    all_ok
}

async fn check_host(host: &HostConfig, creds: &Credentials) -> anyhow::Result<String> {
    let creds = creds.clone().map_err(SshError::Key)?;
    let client = SshClient::connect(host, &creds).await?;
    let cmd = snapshot_command();
    // Two reads 1 s apart: CPU usage is the difference between them.
    let first = parse_snapshot(&client.exec(&cmd).await?, None);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let snap = parse_snapshot(&client.exec(&cmd).await?, first.cpu);
    let m = snap.metrics;
    let pct = |v: Option<f64>| v.map_or("?".into(), |p| format!("{p:.0}%"));
    let docker = match &snap.containers {
        Some(c) => {
            let running = c.iter().filter(|c| c.state == "running").count();
            let total = c.len();
            t!(
                format!("{running}/{total} containers running"),
                format!("{running}/{total} containers rodando"),
                format!("{running}/{total} contenedores en ejecución"),
            )
        }
        None => t!(
            "Docker unavailable or no permission",
            "Docker indisponível ou sem permissão",
            "Docker no disponible o sin permiso",
        )
        .to_string(),
    };
    Ok(format!(
        "CPU {}  {} {}  {} {}  Load {:.2}  ·  {docker}",
        pct(m.cpu_pct),
        t!("Mem", "Mem", "Mem"),
        pct(m.mem_pct()),
        t!("Disk", "Disco", "Disco"),
        pct(m.disk_used_pct),
        m.load[0],
    ))
}
