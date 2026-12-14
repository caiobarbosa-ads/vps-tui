//! Application state and key handling. No I/O: data only.

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::config::Config;
use crate::events::{AppEvent, HostCommand, LogTarget};

/// Log lines kept in memory for the followed container.
pub const MAX_LOG_LINES: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
pub enum HostStatus {
    Connecting,
    Connected,
    Reconnecting {
        attempt: u32,
        retry_at: Instant,
        reason: String,
    },
    /// An error that won't fix itself (key rejected, server not in
    /// known_hosts...): waits for the user to fix it and press `r`.
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metrics {
    /// `None` on the first reading: CPU usage is the difference between two.
    pub cpu_pct: Option<f64>,
    pub mem_used_kb: u64,
    pub mem_total_kb: u64,
    pub disk_used_pct: Option<f64>,
    pub load: [f64; 3],
    pub uptime_secs: u64,
}

impl Metrics {
    pub fn mem_pct(&self) -> Option<f64> {
        (self.mem_total_kb > 0).then(|| self.mem_used_kb as f64 * 100.0 / self.mem_total_kb as f64)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub name: String,
    pub image: String,
    /// running, exited, restarting, paused...
    pub state: String,
    /// Docker's text, e.g. "Up 3 hours".
    pub status: String,
}

pub struct HostState {
    pub name: String,
    pub status: HostStatus,
    /// `None` until the first reading.
    pub metrics: Option<Metrics>,
    pub containers: Option<Vec<Container>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Hosts,
    Containers,
    /// Only while logs are open.
    Logs,
}

pub struct LogView {
    pub host: usize,
    pub container: String,
    pub stream: u64,
    pub lines: VecDeque<String>,
    /// Lines between the bottom of the view and the newest line (0 = live).
    pub scroll: usize,
    /// Paused: new lines are kept but the view stays still.
    pub paused: bool,
    /// Lines that arrived while paused.
    pub unseen: usize,
    /// Only lines containing this text (case-insensitive) are shown.
    pub filter: String,
}

impl LogView {
    pub fn matches(&self, line: &str) -> bool {
        self.filter.is_empty() || line.to_lowercase().contains(&self.filter.to_lowercase())
    }

    pub fn visible(&self) -> impl Iterator<Item = &String> {
        self.lines.iter().filter(|l| self.matches(l))
    }

    fn scroll_by(&mut self, delta: isize, page: usize) {
        let max = self.visible().count().saturating_sub(page);
        self.scroll = self.scroll.saturating_add_signed(delta).min(max);
        if self.scroll > 0 {
            self.paused = true;
        }
    }

    fn resume(&mut self) {
        self.scroll = 0;
        self.paused = false;
        self.unseen = 0;
    }
}

pub enum Action {
    Quit,
    Send(Vec<(usize, HostCommand)>),
}

pub struct AppState {
    pub hosts: Vec<HostState>,
    pub selected_host: usize,
    pub selected_container: usize,
    pub focus: Focus,
    pub logs: Option<LogView>,
    /// Text being typed after `/`, applied live as the log filter.
    pub input: Option<String>,
    pub help: bool,
    /// Height of the log area in the last frame: one PgUp/PgDn page.
    pub log_page: Cell<usize>,
    next_stream: u64,
}

impl AppState {
    pub fn new(cfg: &Config) -> Self {
        Self {
            hosts: cfg
                .hosts
                .iter()
                .map(|h| HostState {
                    name: h.name.clone(),
                    status: HostStatus::Connecting,
                    metrics: None,
                    containers: None,
                })
                .collect(),
            selected_host: 0,
            selected_container: 0,
            focus: Focus::Hosts,
            logs: None,
            input: None,
            help: false,
            log_page: Cell::new(10),
            next_stream: 0,
        }
    }

    pub fn current_containers(&self) -> &[Container] {
        self.hosts[self.selected_host]
            .containers
            .as_deref()
            .unwrap_or_default()
    }

    pub fn apply(&mut self, event: AppEvent) {
        match event {
            AppEvent::Status { host, status } => self.hosts[host].status = status,
            AppEvent::Snapshot {
                host,
                metrics,
                containers,
            } => {
                let h = &mut self.hosts[host];
                h.metrics = Some(metrics);
                h.containers = containers;
                if host == self.selected_host {
                    let n = self.current_containers().len();
                    self.selected_container = self.selected_container.min(n.saturating_sub(1));
                }
            }
            AppEvent::Log { stream, line } => {
                if let Some(view) = self.logs.as_mut().filter(|v| v.stream == stream) {
                    if view.lines.len() == MAX_LOG_LINES {
                        view.lines.pop_front();
                    }
                    // Paused: push the view up by one so it stays on the same lines.
                    if view.paused && view.matches(&line) {
                        view.scroll += 1;
                        view.unseen += 1;
                    }
                    view.lines.push_back(line);
                }
            }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Option<Action> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }
        if self.help {
            self.help = false;
            return None;
        }
        if self.input.is_some() {
            self.on_input_key(key.code);
            return None;
        }
        let page = self.log_page.get().max(1);
        match key.code {
            KeyCode::Char('q') => return Some(Action::Quit),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Tab | KeyCode::Right => self.cycle_focus(1),
            KeyCode::BackTab | KeyCode::Left => self.cycle_focus(-1),
            KeyCode::Up | KeyCode::Char('k') => self.move_or_scroll(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_or_scroll(1),
            KeyCode::PageUp => self.scroll_logs(page as isize, page),
            KeyCode::PageDown => self.scroll_logs(-(page as isize), page),
            KeyCode::Home | KeyCode::Char('g') => self.scroll_logs(isize::MAX, page),
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(v) = self.logs.as_mut() {
                    v.resume();
                }
            }
            KeyCode::Char('p') | KeyCode::Char(' ') => {
                if let Some(v) = self.logs.as_mut() {
                    if v.paused {
                        v.resume();
                    } else {
                        v.paused = true;
                    }
                }
            }
            KeyCode::Char('/') => {
                if let Some(v) = &self.logs {
                    self.input = Some(v.filter.clone());
                }
            }
            KeyCode::Enter => match self.focus {
                Focus::Hosts => self.focus = Focus::Containers,
                Focus::Containers => return self.follow_selected(),
                Focus::Logs => {}
            },
            KeyCode::Esc => {
                // First Esc clears the filter, the next one closes the logs.
                if let Some(v) = self.logs.as_mut().filter(|v| !v.filter.is_empty()) {
                    v.filter.clear();
                    v.resume();
                    return None;
                }
                return self.stop_logs().map(|cmd| Action::Send(vec![cmd]));
            }
            KeyCode::Char('r') => {
                let host = self.selected_host;
                if matches!(self.hosts[host].status, HostStatus::Failed { .. }) {
                    return Some(Action::Send(vec![(host, HostCommand::Retry)]));
                }
            }
            _ => {}
        }
        None
    }

    /// Typing the filter: it applies on every key, so the user sees the result.
    fn on_input_key(&mut self, code: KeyCode) {
        let (Some(input), Some(view)) = (self.input.as_mut(), self.logs.as_mut()) else {
            self.input = None;
            return;
        };
        match code {
            KeyCode::Enter => {
                self.input = None;
                return;
            }
            KeyCode::Esc => {
                input.clear();
                self.input = None;
            }
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char(c) => input.push(c),
            _ => return,
        }
        view.filter = self.input.clone().unwrap_or_default();
        view.resume();
    }

    fn cycle_focus(&mut self, delta: isize) {
        let mut order = vec![Focus::Hosts, Focus::Containers];
        if self.logs.is_some() {
            order.push(Focus::Logs);
        }
        let i = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = order[(i as isize + delta).rem_euclid(order.len() as isize) as usize];
    }

    fn move_or_scroll(&mut self, delta: isize) {
        if self.focus == Focus::Logs {
            // Up = older lines = more scroll.
            self.scroll_logs(-delta, self.log_page.get().max(1));
        } else {
            self.move_selection(delta);
        }
    }

    fn scroll_logs(&mut self, delta: isize, page: usize) {
        if let Some(v) = self.logs.as_mut() {
            v.scroll_by(delta, page);
            if v.scroll == 0 && delta < 0 {
                v.resume();
            }
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let (selected, len) = match self.focus {
            Focus::Hosts => (&mut self.selected_host, self.hosts.len()),
            Focus::Containers => {
                let len = self.current_containers().len();
                (&mut self.selected_container, len)
            }
            Focus::Logs => return,
        };
        if len == 0 {
            return;
        }
        *selected = selected.saturating_add_signed(delta).min(len - 1);
        if self.focus == Focus::Hosts {
            self.selected_container = 0;
        }
    }

    fn follow_selected(&mut self) -> Option<Action> {
        let container = self
            .current_containers()
            .get(self.selected_container)?
            .name
            .clone();
        let host = self.selected_host;
        let mut cmds: Vec<_> = self.stop_logs().into_iter().collect();
        self.next_stream += 1;
        let stream = self.next_stream;
        cmds.push((
            host,
            HostCommand::FollowLogs(Some(LogTarget {
                stream,
                container: container.clone(),
            })),
        ));
        self.logs = Some(LogView {
            host,
            container,
            stream,
            lines: VecDeque::new(),
            scroll: 0,
            paused: false,
            unseen: 0,
            filter: String::new(),
        });
        Some(Action::Send(cmds))
    }

    fn stop_logs(&mut self) -> Option<(usize, HostCommand)> {
        self.input = None;
        if self.focus == Focus::Logs {
            self.focus = Focus::Containers;
        }
        self.logs
            .take()
            .map(|v| (v.host, HostCommand::FollowLogs(None)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HostConfig;

    fn state(n: usize) -> AppState {
        let hosts = (0..n)
            .map(|i| HostConfig {
                name: format!("h{i}"),
                host: "x".into(),
                port: 22,
                user: "u".into(),
                key_path: None,
            })
            .collect();
        AppState::new(&Config {
            language: None,
            hosts,
        })
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn containers(names: &[&str]) -> Option<Vec<Container>> {
        Some(
            names
                .iter()
                .map(|n| Container {
                    name: n.to_string(),
                    image: "img".into(),
                    state: "running".into(),
                    status: "Up".into(),
                })
                .collect(),
        )
    }

    #[test]
    fn selection_is_clamped() {
        let mut s = state(2);
        s.on_key(key(KeyCode::Up));
        assert_eq!(s.selected_host, 0);
        s.on_key(key(KeyCode::Down));
        s.on_key(key(KeyCode::Down));
        assert_eq!(s.selected_host, 1);
    }

    #[test]
    fn following_on_another_host_stops_previous_and_ignores_stale_lines() {
        let mut s = state(2);
        for host in 0..2 {
            s.apply(AppEvent::Snapshot {
                host,
                metrics: Metrics::default(),
                containers: containers(&["web"]),
            });
        }
        s.on_key(key(KeyCode::Enter)); // focus moves to containers
        let Some(Action::Send(first)) = s.on_key(key(KeyCode::Enter)) else {
            panic!()
        };
        assert_eq!(first.len(), 1);
        let old_stream = s.logs.as_ref().unwrap().stream;

        s.on_key(key(KeyCode::BackTab)); // containers -> servers
        s.on_key(key(KeyCode::Down));
        s.on_key(key(KeyCode::Tab));
        let Some(Action::Send(cmds)) = s.on_key(key(KeyCode::Enter)) else {
            panic!()
        };
        assert_eq!(cmds[0], (0, HostCommand::FollowLogs(None)));
        assert_eq!(cmds[1].0, 1);

        s.apply(AppEvent::Log {
            stream: old_stream,
            line: "velha".into(),
        });
        let new_stream = s.logs.as_ref().unwrap().stream;
        s.apply(AppEvent::Log {
            stream: new_stream,
            line: "nova".into(),
        });
        assert_eq!(s.logs.as_ref().unwrap().lines, ["nova"]);
    }

    #[test]
    fn container_selection_clamped_when_list_shrinks() {
        let mut s = state(1);
        s.apply(AppEvent::Snapshot {
            host: 0,
            metrics: Metrics::default(),
            containers: containers(&["a", "b", "c"]),
        });
        s.focus = Focus::Containers;
        s.on_key(key(KeyCode::Down));
        s.on_key(key(KeyCode::Down));
        s.apply(AppEvent::Snapshot {
            host: 0,
            metrics: Metrics::default(),
            containers: containers(&["a"]),
        });
        assert_eq!(s.selected_container, 0);
    }

    fn log(s: &mut AppState, line: &str) {
        let stream = s.logs.as_ref().unwrap().stream;
        s.apply(AppEvent::Log {
            stream,
            line: line.into(),
        });
    }

    fn open_logs() -> AppState {
        let mut s = state(1);
        s.apply(AppEvent::Snapshot {
            host: 0,
            metrics: Metrics::default(),
            containers: containers(&["web"]),
        });
        s.focus = Focus::Containers;
        s.on_key(key(KeyCode::Enter));
        s
    }

    #[test]
    fn pause_keeps_view_still_and_end_resumes() {
        let mut s = open_logs();
        s.log_page.set(2);
        for i in 0..5 {
            log(&mut s, &format!("l{i}"));
        }
        s.on_key(key(KeyCode::PageUp));
        assert_eq!(s.logs.as_ref().unwrap().scroll, 2);
        assert!(s.logs.as_ref().unwrap().paused);
        log(&mut s, "new");
        let v = s.logs.as_ref().unwrap();
        assert_eq!((v.scroll, v.unseen), (3, 1));
        s.on_key(key(KeyCode::End));
        let v = s.logs.as_ref().unwrap();
        assert_eq!((v.scroll, v.paused, v.unseen), (0, false, 0));
        // Can't scroll past the oldest line.
        s.on_key(key(KeyCode::Home));
        assert_eq!(s.logs.as_ref().unwrap().scroll, 6 - 2);
    }

    #[test]
    fn filter_is_typed_live_and_esc_clears_before_closing() {
        let mut s = open_logs();
        for l in ["GET /", "ERROR db", "error cache"] {
            log(&mut s, l);
        }
        s.on_key(key(KeyCode::Char('/')));
        for c in "err".chars() {
            s.on_key(key(KeyCode::Char(c)));
        }
        // 'q' while typing is text, not quit.
        assert!(s.on_key(key(KeyCode::Char('q'))).is_none());
        s.on_key(key(KeyCode::Backspace));
        s.on_key(key(KeyCode::Enter));
        assert_eq!(s.logs.as_ref().unwrap().visible().count(), 2);
        s.on_key(key(KeyCode::Esc));
        assert!(s.logs.as_ref().unwrap().filter.is_empty());
        assert!(s.on_key(key(KeyCode::Esc)).is_some());
        assert!(s.logs.is_none());
    }
}
