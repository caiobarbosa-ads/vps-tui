//! Messages between the host tasks and the UI.

use crate::state::{Container, HostStatus, Metrics};

/// Host -> UI. `host` is the host's index in hosts.toml.
#[derive(Debug)]
pub enum AppEvent {
    Status {
        host: usize,
        status: HostStatus,
    },
    Snapshot {
        host: usize,
        metrics: Metrics,
        /// `None`: Docker not installed or no permission.
        containers: Option<Vec<Container>>,
    },
    Log {
        stream: u64,
        line: String,
    },
}

/// UI -> host.
#[derive(Debug, Clone, PartialEq)]
pub enum HostCommand {
    /// Starts following a container's logs (or stops, with `None`).
    FollowLogs(Option<LogTarget>),
    /// Connects again a host in `HostStatus::Failed`.
    Retry,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogTarget {
    /// Identifies the stream: lines from an old stream are dropped by the UI.
    pub stream: u64,
    pub container: String,
}
