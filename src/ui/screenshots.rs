//! README screenshots: the real UI, fed with the `--demo` data, drawn into
//! ratatui's test buffer and written as SVG. No terminal recorder needed.
//!
//! cargo test screenshots -- --ignored

use std::fmt::Write as _;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::Terminal;

use crate::demo;
use crate::events::AppEvent;
use crate::i18n::{self, Lang};
use crate::state::AppState;

const COLS: u16 = 120;
const ROWS: u16 = 34;
const CELL_W: f32 = 8.4;
const CELL_H: f32 = 18.0;
const BG: &str = "#1e1e2e";
const FG: &str = "#cdd6f4";

fn press(s: &mut AppState, code: KeyCode) {
    s.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// All demo hosts read once, logs of `api` on web-prod open.
fn demo_state() -> AppState {
    let cfg = demo::config();
    let mut s = AppState::new(&cfg);
    for id in 0..cfg.hosts.len() {
        let mut rng = demo::Rng::new(id);
        s.apply(AppEvent::Status {
            host: id,
            status: demo::status(id),
        });
        if matches!(demo::status(id), crate::state::HostStatus::Connected) {
            s.apply(demo::snapshot(id, &mut rng));
        }
    }
    press(&mut s, KeyCode::Enter); // to containers
    press(&mut s, KeyCode::Down); // api
    press(&mut s, KeyCode::Enter); // follow logs
    let stream = s.logs.as_ref().unwrap().stream;
    let mut rng = demo::Rng::new(7);
    for n in 0..80 {
        let line = demo::log_line(n, &mut rng);
        s.apply(AppEvent::Log { stream, line });
    }
    s
}

#[test]
#[ignore = "writes docs/*.svg; run on purpose"]
fn screenshots() {
    for (lang, code) in [(Lang::En, "en"), (Lang::Pt, "pt"), (Lang::Es, "es")] {
        i18n::set(lang);
        let mut s = demo_state();
        save(&s, &format!("docs/dashboard-{code}.svg"));

        // Filtered, then paused: what the log tools look like.
        press(&mut s, KeyCode::Char('/'));
        for c in "slow".chars() {
            press(&mut s, KeyCode::Char(c));
        }
        press(&mut s, KeyCode::Enter);
        press(&mut s, KeyCode::Char('p'));
        let stream = s.logs.as_ref().unwrap().stream;
        let mut rng = demo::Rng::new(9);
        for n in 80..95 {
            let line = demo::log_line(n, &mut rng);
            s.apply(AppEvent::Log { stream, line });
        }
        save(&s, &format!("docs/logs-{code}.svg"));
    }
    i18n::set(Lang::En);
}

fn save(s: &AppState, path: &str) {
    let mut term = Terminal::new(TestBackend::new(COLS, ROWS)).unwrap();
    term.draw(|f| super::draw(f, s)).unwrap();
    std::fs::create_dir_all("docs").unwrap();
    std::fs::write(path, svg(term.backend().buffer())).unwrap();
}

fn svg(buf: &Buffer) -> String {
    let (w, h) = (
        buf.area.width as f32 * CELL_W,
        buf.area.height as f32 * CELL_H,
    );
    let pad = 16.0;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{tw}" height="{th}" viewBox="0 0 {tw} {th}">
<rect width="100%" height="100%" rx="10" fill="{BG}"/>
<g transform="translate({pad},{pad})" font-family="'Cascadia Mono','JetBrains Mono',Menlo,Consolas,monospace" font-size="14">
"#,
        tw = w + 2.0 * pad,
        th = h + 2.0 * pad,
    );
    for y in 0..buf.area.height {
        let mut x = 0;
        while x < buf.area.width {
            // A run of cells with the same style becomes one <text>.
            let style = buf[(x, y)].style();
            let start = x;
            let mut text = String::new();
            while x < buf.area.width && buf[(x, y)].style() == style {
                text.push_str(buf[(x, y)].symbol());
                x += 1;
            }
            let reversed = style.add_modifier.contains(Modifier::REVERSED);
            let (mut fg, mut bg) = (color(style.fg, FG), color(style.bg, BG));
            if reversed {
                std::mem::swap(&mut fg, &mut bg);
            }
            let (px, py, len) = (
                start as f32 * CELL_W,
                y as f32 * CELL_H,
                (x - start) as f32 * CELL_W,
            );
            if bg != BG {
                let _ = writeln!(
                    out,
                    r#"<rect x="{px}" y="{py}" width="{len}" height="{CELL_H}" fill="{bg}"/>"#
                );
            }
            if text.trim().is_empty() {
                continue;
            }
            let bold = if style.add_modifier.contains(Modifier::BOLD) {
                r#" font-weight="bold""#
            } else {
                ""
            };
            let dim = if style.add_modifier.contains(Modifier::DIM) {
                r#" opacity="0.6""#
            } else {
                ""
            };
            // One x per character pins every glyph to the grid, whatever the font.
            let xs: Vec<String> = (start..x)
                .map(|c| (c as f32 * CELL_W).to_string())
                .collect();
            let _ = writeln!(
                out,
                r#"<text x="{}" y="{}" fill="{fg}"{bold}{dim}>{}</text>"#,
                xs.join(" "),
                py + CELL_H * 0.75,
                escape(&text)
            );
        }
    }
    out.push_str("</g>\n</svg>\n");
    out
}

/// Catppuccin Mocha: readable on GitHub's light and dark themes.
fn color(c: Option<Color>, default: &'static str) -> String {
    let hex = match c {
        None | Some(Color::Reset) => default,
        Some(Color::Black) => "#11111b",
        Some(Color::Red | Color::LightRed) => "#f38ba8",
        Some(Color::Green | Color::LightGreen) => "#a6e3a1",
        Some(Color::Yellow | Color::LightYellow) => "#f9e2af",
        Some(Color::Blue | Color::LightBlue) => "#89b4fa",
        Some(Color::Magenta | Color::LightMagenta) => "#cba6f7",
        Some(Color::Cyan | Color::LightCyan) => "#89dceb",
        Some(Color::Gray) => "#bac2de",
        Some(Color::DarkGray) => "#6c7086",
        Some(Color::White) => "#ffffff",
        Some(Color::Rgb(r, g, b)) => return format!("#{r:02x}{g:02x}{b:02x}"),
        Some(Color::Indexed(_)) => default,
    };
    hex.to_string()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        // A no-break space is never collapsed, so each one keeps its cell.
        .replace(' ', "\u{a0}")
}
