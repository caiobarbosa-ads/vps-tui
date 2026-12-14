//! `?` window with every key.

use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;

use super::panel;
use crate::t;

pub fn draw(f: &mut Frame, area: Rect) {
    let keys: [(&str, &str); 13] = [
        (
            "Tab / ← →",
            t!("switch panel", "trocar de painel", "cambiar de panel"),
        ),
        (
            "↑ ↓ / j k",
            t!("move or scroll", "mover ou rolar", "mover o desplazar"),
        ),
        (
            "Enter",
            t!(
                "open containers / follow logs",
                "abrir containers / acompanhar logs",
                "abrir contenedores / seguir logs"
            ),
        ),
        (
            "PgUp PgDn",
            t!(
                "scroll logs one page",
                "rolar os logs uma página",
                "desplazar los logs una página"
            ),
        ),
        (
            "g / Home",
            t!("oldest log line", "linha mais antiga", "línea más antigua"),
        ),
        (
            "G / End",
            t!(
                "newest line, live again",
                "linha mais nova, ao vivo de novo",
                "línea más nueva, en vivo otra vez"
            ),
        ),
        (
            "p / Space",
            t!(
                "pause or resume logs",
                "pausar ou continuar os logs",
                "pausar o reanudar los logs"
            ),
        ),
        (
            "/",
            t!(
                "filter log lines",
                "filtrar as linhas do log",
                "filtrar las líneas del log"
            ),
        ),
        (
            "Esc",
            t!(
                "clear filter, then close logs",
                "limpar filtro, depois fechar logs",
                "borrar filtro, luego cerrar logs"
            ),
        ),
        (
            "r",
            t!(
                "retry a server that needs attention",
                "tentar de novo um servidor com erro",
                "reintentar un servidor con error"
            ),
        ),
        ("?", t!("this help", "esta ajuda", "esta ayuda")),
        ("q", t!("quit", "sair", "salir")),
        (
            "Ctrl+C",
            t!(
                "quit, from anywhere",
                "sair, de qualquer lugar",
                "salir, desde cualquier lugar"
            ),
        ),
    ];
    let width = 62.min(area.width);
    let height = (keys.len() as u16 + 4).min(area.height);
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [rect] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);

    let mut lines: Vec<Line> = keys
        .iter()
        .map(|(k, d)| Line::from(vec![format!(" {k:<11}").cyan().bold(), (*d).into()]))
        .collect();
    lines.push(Line::default());
    lines.push(
        t!(
            " Any key closes this window.",
            " Qualquer tecla fecha esta janela.",
            " Cualquier tecla cierra esta ventana."
        )
        .dark_gray()
        .into(),
    );
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(lines).block(panel(
            Line::from(t!(" Keys ", " Teclas ", " Teclas ")),
            true,
        )),
        rect,
    );
}
