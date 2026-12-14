//! Commands run on the servers and the parser of their output.
//! Everything comes from /proc, df and docker: nothing is installed.

use crate::state::{Container, Metrics};

const SEP: &str = "@@vps-tui@@";
const NO_DOCKER: &str = "@@no-docker@@";

/// One round trip per reading: sections separated by `SEP`.
pub fn snapshot_command() -> String {
    format!(
        "cat /proc/loadavg; echo {SEP}; head -n1 /proc/stat; echo {SEP}; \
         grep -E '^(MemTotal|MemAvailable):' /proc/meminfo; echo {SEP}; \
         df -Pk / | tail -n1; echo {SEP}; cat /proc/uptime; echo {SEP}; \
         docker ps -a --format '{{{{.Names}}}}\t{{{{.Image}}}}\t{{{{.State}}}}\t{{{{.Status}}}}' 2>/dev/null \
         || echo {NO_DOCKER}"
    )
}

/// Cumulative counters from /proc/stat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

pub struct Snapshot {
    pub metrics: Metrics,
    pub containers: Option<Vec<Container>>,
    pub cpu: Option<CpuTimes>,
}

pub fn parse_snapshot(out: &str, prev: Option<CpuTimes>) -> Snapshot {
    let mut sections = vec![Vec::new()];
    for line in out.lines() {
        if line.trim() == SEP {
            sections.push(Vec::new());
        } else {
            sections.last_mut().unwrap().push(line);
        }
    }
    let section = |i: usize| sections.get(i).map(Vec::as_slice).unwrap_or_default();

    let mut m = Metrics::default();
    if let Some(l) = section(0).first() {
        for (slot, v) in m.load.iter_mut().zip(l.split_whitespace()) {
            *slot = v.parse().unwrap_or(0.0);
        }
    }

    let cpu = section(1).first().and_then(|l| parse_cpu(l));
    if let (Some(prev), Some(now)) = (prev, cpu) {
        let total = now.total.saturating_sub(prev.total);
        let idle = now.idle.saturating_sub(prev.idle);
        if total > 0 {
            m.cpu_pct = Some(total.saturating_sub(idle) as f64 * 100.0 / total as f64);
        }
    }

    let mut available = 0;
    for l in section(2) {
        let mut it = l.split_whitespace();
        let (key, val) = (it.next(), it.next().and_then(|v| v.parse::<u64>().ok()));
        match (key, val) {
            (Some("MemTotal:"), Some(v)) => m.mem_total_kb = v,
            (Some("MemAvailable:"), Some(v)) => available = v,
            _ => {}
        }
    }
    m.mem_used_kb = m.mem_total_kb.saturating_sub(available);

    m.disk_used_pct = section(3)
        .first()
        .and_then(|l| l.split_whitespace().nth(4))
        .and_then(|p| p.trim_end_matches('%').parse().ok());

    m.uptime_secs = section(4)
        .first()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(0, |v| v as u64);

    let docker = section(5);
    let docker_ran = sections.len() > 5 && !docker.iter().any(|l| l.trim() == NO_DOCKER);
    let containers = docker_ran.then(|| {
        docker
            .iter()
            .filter_map(|l| {
                let mut f = l.splitn(4, '\t');
                Some(Container {
                    name: f.next()?.to_string(),
                    image: f.next()?.to_string(),
                    state: f.next()?.to_string(),
                    status: f.next()?.to_string(),
                })
            })
            .collect()
    });

    Snapshot {
        metrics: m,
        containers,
        cpu,
    }
}

/// `cpu user nice system idle iowait irq softirq steal ...`
fn parse_cpu(line: &str) -> Option<CpuTimes> {
    let mut it = line.split_whitespace();
    if it.next()? != "cpu" {
        return None;
    }
    // guest/guest_nice are already counted in user/nice: only the first 8
    let v: Vec<u64> = it.take(8).map(|x| x.parse().unwrap_or(0)).collect();
    if v.len() < 5 {
        return None;
    }
    Some(CpuTimes {
        total: v.iter().sum(),
        idle: v[3] + v[4],
    })
}

/// Live logs command. `None` if the name is not a valid Docker name: the
/// name comes from the server and goes into a shell, so it is not trusted.
pub fn logs_command(container: &str) -> Option<String> {
    let mut chars = container.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    (first_ok && rest_ok).then(|| format!("docker logs -f --tail 200 {container} 2>&1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(stat: &str, docker: &str) -> String {
        format!(
            "0.52 0.41 0.30 1/321 4567\n{SEP}\n{stat}\n{SEP}\nMemTotal:        4000000 kB\nMemAvailable:    1000000 kB\n{SEP}\n/dev/sda1 100 50 50 47% /\n{SEP}\n93784.21 100.00\n{SEP}\n{docker}"
        )
    }

    #[test]
    fn parses_all_sections() {
        let out = sample(
            "cpu  100 0 100 700 100 0 0 0 0 0",
            "web\tnginx:1.27\trunning\tUp 3 hours\ndb\tpostgres:16\texited\tExited (0) 2 days ago\n",
        );
        let s = parse_snapshot(&out, None);
        assert_eq!(s.metrics.load, [0.52, 0.41, 0.30]);
        assert_eq!(s.metrics.cpu_pct, None, "primeira leitura não tem CPU");
        assert_eq!(
            s.cpu,
            Some(CpuTimes {
                total: 1000,
                idle: 800
            })
        );
        assert_eq!(s.metrics.mem_used_kb, 3_000_000);
        assert_eq!(s.metrics.disk_used_pct, Some(47.0));
        assert_eq!(s.metrics.uptime_secs, 93784);
        let c = s.containers.unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].state, "exited");
        assert_eq!(c[0].status, "Up 3 hours");
    }

    #[test]
    fn cpu_is_delta_between_reads() {
        let out = sample("cpu  150 0 150 750 150 0 0 0 0 0", "");
        let s = parse_snapshot(
            &out,
            Some(CpuTimes {
                total: 1000,
                idle: 800,
            }),
        );
        // +200 total, +100 idle => 50% busy
        assert_eq!(s.metrics.cpu_pct, Some(50.0));
        assert_eq!(s.containers, Some(vec![]));
    }

    #[test]
    fn missing_docker_is_none() {
        let s = parse_snapshot(&sample("cpu 1 1 1 1 1", NO_DOCKER), None);
        assert_eq!(s.containers, None);
    }

    #[test]
    fn garbage_does_not_panic() {
        let s = parse_snapshot("lixo\nsem separador", None);
        assert_eq!(s.metrics.mem_total_kb, 0);
        assert_eq!(s.containers, None);
    }

    #[test]
    fn logs_command_rejects_shell_injection() {
        assert!(logs_command("my-app_1.web").is_some());
        assert!(logs_command("x; rm -rf /").is_none());
        assert!(logs_command("$(id)").is_none());
        assert!(logs_command("-f").is_none());
        assert!(logs_command("").is_none());
    }
}
