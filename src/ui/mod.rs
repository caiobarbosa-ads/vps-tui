//! Drawing. Only reads the AppState: no I/O here.

mod containers;
mod help;
mod hosts_panel;
mod logs_panel;
#[cfg(test)]
mod screenshots;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};
use ratatui::Frame;

use crate::state::{AppState, Focus, HostStatus};
use crate::t;

/// Restores the terminal (raw mode and alternate screen) when leaving the
/// scope, also on errors. Panics are covered by `ratatui::init`'s hook.
pub struct RestoreOnDrop;

impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

pub fn draw(f: &mut Frame, s: &AppState) {
    let [header, body, logs, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Percentage(45),
        Constraint::Min(6),
        Constraint::Length(1),
    ])
    .areas(f.area());

    // Narrow terminal: hosts above containers.
    let split = if body.width >= 100 {
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)])
    } else {
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
    };
    let [hosts_area, containers_area] = split.areas(body);

    draw_header(f, header, s);
    hosts_panel::draw(f, hosts_area, s);
    containers::draw(f, containers_area, s);
    logs_panel::draw(f, logs, s);
    draw_footer(f, footer, s);
    if s.help {
        help::draw(f, f.area());
    }
}

/// Block with a highlighted border when the panel has the keyboard focus.
fn panel(title: Line<'static>, focused: bool) -> Block<'static> {
    let (border, title_style) = if focused {
        (Style::new().fg(Color::Cyan), Style::new().bold())
    } else {
        (Style::new().fg(Color::DarkGray), Style::new())
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(title.style(title_style))
}

fn draw_header(f: &mut Frame, area: Rect, s: &AppState) {
    let online = s
        .hosts
        .iter()
        .filter(|h| h.status == HostStatus::Connected)
        .count();
    let total = s.hosts.len();
    let color = if online == total {
        Color::Green
    } else {
        Color::Yellow
    };
    let line = Line::from(vec![
        " vps-tui ".bold().reversed(),
        "  ".into(),
        Span::styled(
            format!("{online}/{total} online"),
            Style::new().fg(color).bold(),
        ),
    ]);
    f.render_widget(line, area);
}

fn draw_footer(f: &mut Frame, area: Rect, s: &AppState) {
    if s.input.is_some() {
        let keys = [
            (
                "Enter",
                t!("keep filter", "manter filtro", "mantener filtro"),
            ),
            ("Esc", t!("clear filter", "limpar filtro", "borrar filtro")),
        ];
        f.render_widget(key_line(&keys), area);
        return;
    }
    let mut keys = vec![("Tab", t!("switch panel", "trocar painel", "cambiar panel"))];
    match s.focus {
        Focus::Hosts => keys.push(("Enter", t!("containers", "containers", "contenedores"))),
        Focus::Containers => keys.push(("Enter", t!("follow logs", "ver logs", "ver logs"))),
        Focus::Logs => keys.push(("↑↓ PgUp", t!("scroll", "rolar", "desplazar"))),
    }
    if matches!(s.hosts[s.selected_host].status, HostStatus::Failed { .. }) {
        keys.push(("r", t!("retry", "tentar de novo", "reintentar")));
    }
    if let Some(v) = &s.logs {
        keys.push(("/", t!("filter", "filtrar", "filtrar")));
        keys.push((
            "p",
            match v.paused {
                true => t!("resume", "continuar", "reanudar"),
                false => t!("pause", "pausar", "pausar"),
            },
        ));
        keys.push(("Esc", t!("close logs", "fechar logs", "cerrar logs")));
    }
    keys.push(("?", t!("help", "ajuda", "ayuda")));
    keys.push(("q", t!("quit", "sair", "salir")));
    f.render_widget(key_line(&keys), area);
}

fn key_line(keys: &[(&str, &str)]) -> Line<'static> {
    let spans: Vec<Span> = keys
        .iter()
        .flat_map(|(k, d)| [format!(" {k} ").black().on_gray(), format!(" {d}  ").into()])
        .collect();
    Line::from(spans)
}

/// Color by usage: green, yellow from 75%, red from 90%.
fn usage_color(pct: f64) -> Color {
    match pct {
        p if p >= 90.0 => Color::Red,
        p if p >= 75.0 => Color::Yellow,
        _ => Color::Green,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use crate::events::AppEvent;
    use crate::state::{AppState, Container, HostStatus, Metrics};

    /// Demo-like state: one host online with logs open and filtered, one
    /// reconnecting, one failed.
    fn busy_state() -> AppState {
        let mut s = AppState::new(&crate::demo::config());
        let metrics = Metrics {
            cpu_pct: Some(93.0),
            mem_used_kb: 820,
            mem_total_kb: 1000,
            disk_used_pct: Some(50.0),
            load: [1.0, 0.5, 0.2],
            uptime_secs: 90_000,
        };
        s.apply(AppEvent::Status {
            host: 0,
            status: HostStatus::Connected,
        });
        s.apply(AppEvent::Snapshot {
            host: 0,
            metrics,
            containers: Some(vec![Container {
                name: "api".into(),
                image: "ghcr.io/acme/api:2".into(),
                state: "running".into(),
                status: "Up 2 days".into(),
            }]),
        });
        s.apply(AppEvent::Status {
            host: 1,
            status: HostStatus::Reconnecting {
                attempt: 2,
                retry_at: Instant::now() + Duration::from_secs(5),
                reason: "refused".into(),
            },
        });
        s.apply(AppEvent::Status {
            host: 2,
            status: HostStatus::Failed {
                reason: "key rejected".into(),
            },
        });
        let press = |s: &mut AppState, c| s.on_key(KeyEvent::new(c, KeyModifiers::NONE));
        press(&mut s, KeyCode::Enter);
        press(&mut s, KeyCode::Enter);
        let stream = s.logs.as_ref().unwrap().stream;
        for i in 0..50 {
            let line = format!("\x1b[32mINFO\x1b[0m GET /api/{i} 200 ünïcödé");
            s.apply(AppEvent::Log { stream, line });
        }
        press(&mut s, KeyCode::Char('/'));
        press(&mut s, KeyCode::Char('2'));
        s
    }

    #[test]
    fn renders_at_any_size_without_panicking() {
        let mut s = busy_state();
        for (w, h) in [(160, 48), (100, 30), (80, 24), (40, 12), (12, 4), (1, 1)] {
            for help in [false, true] {
                s.help = help;
                let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
                term.draw(|f| super::draw(f, &s)).unwrap();
            }
        }
    }

    #[test]
    fn header_counts_online_hosts() {
        let s = busy_state();
        let mut term = Terminal::new(TestBackend::new(120, 32)).unwrap();
        term.draw(|f| super::draw(f, &s)).unwrap();
        let screen: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(screen.contains("1/4 online"));
        if std::env::var_os("VPS_TUI_PRINT").is_some() {
            for row in screen.chars().collect::<Vec<_>>().chunks(120) {
                println!("{}", row.iter().collect::<String>());
            }
        }
    }

    /// Container names, statuses and log lines come from the server: no
    /// control character (ESC, BEL, CR...) may reach the terminal, or a
    /// container could send commands to the user's terminal.
    #[test]
    fn server_text_cannot_inject_terminal_control_codes() {
        let evil = "a\x1b]0;pwned\x07b\x1b[2Jc\rd\x08e\x1bPq\x1b\\f\u{9b}g";
        let mut s = AppState::new(&crate::demo::config());
        s.apply(AppEvent::Status {
            host: 0,
            status: HostStatus::Connected,
        });
        s.apply(AppEvent::Snapshot {
            host: 0,
            metrics: Metrics::default(),
            containers: Some(vec![Container {
                name: evil.into(),
                image: evil.into(),
                state: "running".into(),
                status: evil.into(),
            }]),
        });
        s.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        s.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let stream = s.logs.as_ref().unwrap().stream;
        s.apply(AppEvent::Log {
            stream,
            line: evil.into(),
        });
        let mut term = Terminal::new(TestBackend::new(200, 40)).unwrap();
        term.draw(|f| super::draw(f, &s)).unwrap();
        let buffer = term.backend().buffer();
        let screen: String = buffer.content().iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("Logs · a"), "the log title was drawn");
        let control: Vec<&str> = buffer
            .content()
            .iter()
            .map(|c| c.symbol())
            .filter(|s| s.chars().any(char::is_control))
            .collect();
        assert!(
            control.is_empty(),
            "control codes reached the terminal: {control:?}"
        );
    }
}
