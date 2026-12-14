use std::time::Instant;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};
use ratatui::Frame;

use super::{panel, usage_color};
use crate::state::{AppState, Focus, HostState, HostStatus};
use crate::t;

pub fn draw(f: &mut Frame, area: Rect, s: &AppState) {
    let block = panel(
        Line::from(t!(" Servers ", " Servidores ", " Servidores ")),
        s.focus == Focus::Hosts,
    );
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [table_area, detail_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

    let header = Row::new([
        "",
        t!("Server", "Servidor", "Servidor"),
        "CPU",
        "Mem",
        t!("Disk", "Disco", "Disco"),
        "Load",
        "Uptime",
    ])
    .style(Style::new().fg(Color::DarkGray));
    let rows = s.hosts.iter().map(row);
    let widths = [
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(5),
        Constraint::Length(5),
        Constraint::Length(5),
        Constraint::Length(5),
        Constraint::Length(9),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().reversed())
        .column_spacing(1);
    let mut state = TableState::default().with_selected(Some(s.selected_host));
    f.render_stateful_widget(table, table_area, &mut state);

    f.render_widget(
        Paragraph::new(detail(&s.hosts[s.selected_host])),
        detail_area,
    );
}

fn row(h: &HostState) -> Row<'static> {
    let dot = match h.status {
        HostStatus::Connected => "●".green(),
        HostStatus::Connecting => "●".yellow(),
        HostStatus::Reconnecting { .. } => "●".red(),
        HostStatus::Failed { .. } => "✖".red(),
    };
    let online = h.status == HostStatus::Connected;
    let Some(m) = h.metrics.as_ref().filter(|_| online) else {
        // Offline: never show old numbers as if they were current.
        return Row::new([
            Cell::from(dot),
            Cell::from(h.name.clone()),
            Cell::from("–".dark_gray()),
        ]);
    };
    Row::new([
        Cell::from(dot),
        Cell::from(h.name.clone()),
        pct_cell(m.cpu_pct),
        pct_cell(m.mem_pct()),
        pct_cell(m.disk_used_pct),
        Cell::from(format!("{:.2}", m.load[0])),
        Cell::from(uptime(m.uptime_secs)),
    ])
}

fn pct_cell(v: Option<f64>) -> Cell<'static> {
    match v {
        Some(p) => Cell::from(format!("{p:>3.0}%")).style(Style::new().fg(usage_color(p))),
        None => Cell::from("  …"),
    }
}

fn uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    match d {
        0 if h == 0 => format!("{m}min"),
        0 => format!("{h}h {m}min"),
        _ => format!("{d}d {h}h"),
    }
}

/// Bottom line: what is happening with the selected server.
fn detail(h: &HostState) -> Line<'static> {
    match &h.status {
        HostStatus::Connected => Line::from(vec![
            h.name.clone().bold(),
            t!(" connected", " conectado", " conectado").green(),
        ]),
        HostStatus::Connecting => Line::from(vec![
            h.name.clone().bold(),
            t!(" connecting…", " conectando…", " conectando…").yellow(),
        ]),
        HostStatus::Failed { reason } => Line::from(vec![
            h.name.clone().bold(),
            Span::styled(format!(" {reason}"), Style::new().fg(Color::Red)),
            t!(
                " · fix it and press r",
                " · corrija e aperte r",
                " · corrígelo y pulsa r"
            )
            .dark_gray(),
        ]),
        HostStatus::Reconnecting {
            attempt,
            retry_at,
            reason,
        } => {
            let secs = retry_at.saturating_duration_since(Instant::now()).as_secs();
            Line::from(vec![
                h.name.clone().bold(),
                Span::styled(
                    t!(
                        format!(" offline: {reason}"),
                        format!(" sem conexão: {reason}"),
                        format!(" sin conexión: {reason}"),
                    ),
                    Style::new().fg(Color::Red),
                ),
                t!(
                    format!(" · retrying in {secs}s (#{attempt})"),
                    format!(" · nova tentativa em {secs}s (#{attempt})"),
                    format!(" · reintento en {secs}s (#{attempt})"),
                )
                .dark_gray(),
            ])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::uptime;

    #[test]
    fn uptime_format() {
        assert_eq!(uptime(59 * 60), "59min");
        assert_eq!(uptime(3 * 3600 + 120), "3h 2min");
        assert_eq!(uptime(2 * 86_400 + 5 * 3600), "2d 5h");
    }
}
