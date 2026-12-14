use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use super::panel;
use crate::state::{AppState, Focus, HostStatus};
use crate::t;

pub fn draw(f: &mut Frame, area: Rect, s: &AppState) {
    let host = &s.hosts[s.selected_host];
    let count = host
        .containers
        .as_ref()
        .map(|c| format!(" ({})", c.len()))
        .unwrap_or_default();
    let block = panel(
        Line::from(format!(
            " {} · {}{count} ",
            t!("Containers", "Containers", "Contenedores"),
            host.name
        )),
        s.focus == Focus::Containers,
    );

    // Empty states explain what to do, instead of a blank list.
    let empty = match (&host.status, &host.containers) {
        (HostStatus::Failed { .. }, _) => Some(t!(
            "This server needs attention: see the reason in the servers panel.",
            "Este servidor precisa de atenção: veja o motivo no painel de servidores.",
            "Este servidor necesita atención: mira el motivo en el panel de servidores.",
        )),
        (HostStatus::Reconnecting { .. }, _) => Some(t!(
            "Server offline. Containers show up when it is back.",
            "Servidor sem conexão. Os containers aparecem quando ele voltar.",
            "Servidor sin conexión. Los contenedores aparecen cuando vuelva.",
        )),
        (_, _) if host.metrics.is_none() => Some(t!("Loading…", "Carregando…", "Cargando…")),
        (_, None) => Some(t!(
            "Docker not found or no permission. On the server, run: sudo usermod -aG docker $USER (and log in again).",
            "Docker não encontrado ou sem permissão. No servidor, rode: sudo usermod -aG docker $USER (e entre de novo).",
            "Docker no encontrado o sin permiso. En el servidor, ejecuta: sudo usermod -aG docker $USER (y vuelve a entrar).",
        )),
        (_, Some(c)) if c.is_empty() => Some(t!(
            "No containers on this server.",
            "Nenhum container neste servidor.",
            "Ningún contenedor en este servidor.",
        )),
        _ => None,
    };
    if let Some(msg) = empty {
        let p = Paragraph::new(msg.dark_gray())
            .wrap(Wrap { trim: true })
            .block(block);
        f.render_widget(p, area);
        return;
    }

    let rows = s.current_containers().iter().map(|c| {
        let color = match c.state.as_str() {
            "running" => Color::Green,
            "exited" | "dead" => Color::Red,
            _ => Color::Yellow,
        };
        Row::new([
            Cell::from("●").style(Style::new().fg(color)),
            Cell::from(c.name.clone()),
            Cell::from(c.status.clone()).style(Style::new().fg(Color::DarkGray)),
            Cell::from(c.image.clone()).style(Style::new().fg(Color::DarkGray)),
        ])
    });
    let widths = [
        Constraint::Length(1),
        Constraint::Fill(2),
        Constraint::Fill(2),
        Constraint::Fill(2),
    ];
    let header = Row::new([
        "",
        t!("Name", "Nome", "Nombre"),
        "Status",
        t!("Image", "Imagem", "Imagen"),
    ])
    .style(Style::new().fg(Color::DarkGray));
    let table = Table::new(rows, widths)
        .header(header)
        .block(block)
        .row_highlight_style(if s.focus == Focus::Containers {
            Style::new().reversed()
        } else {
            Style::new().bold()
        });
    let mut state = TableState::default().with_selected(Some(s.selected_container));
    f.render_stateful_widget(table, area, &mut state);
}
