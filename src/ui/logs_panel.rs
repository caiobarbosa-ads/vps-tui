use ansi_to_tui::IntoText;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::panel;
use crate::state::{AppState, Focus};
use crate::t;

pub fn draw(f: &mut Frame, area: Rect, s: &AppState) {
    let Some(view) = &s.logs else {
        let block = panel(Line::from(" Logs "), false);
        let hint = t!(
            "Pick a container (Tab goes to the list) and press Enter to follow its logs live.",
            "Escolha um container (Tab vai para a lista) e aperte Enter para acompanhar os logs ao vivo.",
            "Elige un contenedor (Tab va a la lista) y pulsa Enter para seguir sus logs en vivo.",
        );
        f.render_widget(
            Paragraph::new(hint.dark_gray())
                .wrap(Wrap { trim: true })
                .block(block),
            area,
        );
        return;
    };

    let host = &s.hosts[view.host].name;
    let mut title = vec![Span::raw(format!(" Logs · {} @ {host} ", view.container))];
    title.push(if view.paused {
        let unseen = view.unseen;
        let s = if unseen == 1 { "" } else { "s" };
        t!(
            format!(" PAUSED · {unseen} new "),
            format!(" PAUSADO · {unseen} nova{s} "),
            format!(" PAUSADO · {unseen} nueva{s} "),
        )
        .black()
        .on_yellow()
    } else {
        t!(" ● live ", " ● ao vivo ", " ● en vivo ").green()
    });
    if !view.filter.is_empty() {
        let n = view.visible().count();
        title.push(
            t!(
                format!(" filter: {:?} ({n}) ", view.filter),
                format!(" filtro: {:?} ({n}) ", view.filter),
                format!(" filtro: {:?} ({n}) ", view.filter),
            )
            .cyan(),
        );
    }
    let block = panel(Line::from(title), s.focus == Focus::Logs);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let [text_area, input_area] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(u16::from(s.input.is_some())),
    ])
    .areas(inner);
    if let Some(input) = &s.input {
        let prompt = Line::from(vec![
            "/".cyan().bold(),
            Span::raw(input.clone()),
            "▏".cyan(),
        ]);
        f.render_widget(prompt, input_area);
    }

    let height = text_area.height as usize;
    s.log_page.set(height);
    let visible: Vec<&String> = view.visible().collect();
    if visible.is_empty() {
        let msg = match view.filter.is_empty() {
            true => t!(
                "Waiting for lines…",
                "Aguardando linhas…",
                "Esperando líneas…"
            ),
            false => t!(
                "No line matches the filter.",
                "Nenhuma linha bate com o filtro.",
                "Ninguna línea coincide con el filtro.",
            ),
        };
        f.render_widget(Paragraph::new(msg.dark_gray()), text_area);
        return;
    }

    // Only the lines that fit: converting ANSI for 2000 lines per frame would be waste.
    let end = visible.len() - view.scroll.min(visible.len());
    let start = end.saturating_sub(height);
    let lines: Vec<Line> = visible[start..end]
        .iter()
        .flat_map(|l| {
            let text = l
                .as_bytes()
                .into_text()
                .unwrap_or_else(|_| Text::raw((*l).clone()));
            text.lines
        })
        .map(|line| highlight(line, &view.filter))
        .collect();
    f.render_widget(Paragraph::new(lines), text_area);
}

/// Marks the filter text inside a line, keeping the line's own colors.
fn highlight(line: Line<'static>, filter: &str) -> Line<'static> {
    if filter.is_empty() {
        return line;
    }
    let needle = filter.to_lowercase();
    let mark = Style::new().fg(Color::Black).bg(Color::Yellow);
    let mut spans = Vec::new();
    for span in line.spans {
        let text = span.content.to_string();
        let lower = text.to_lowercase();
        // Lowercasing can change byte lengths (rare letters): don't mark then.
        if lower.len() != text.len() {
            spans.push(span);
            continue;
        }
        let mut pos = 0;
        while let Some(i) = lower[pos..].find(&needle) {
            let (a, b) = (pos + i, pos + i + needle.len());
            if a > pos {
                spans.push(Span::styled(text[pos..a].to_string(), span.style));
            }
            spans.push(Span::styled(text[a..b].to_string(), span.style.patch(mark)));
            pos = b;
        }
        if pos < text.len() {
            spans.push(Span::styled(text[pos..].to_string(), span.style));
        }
    }
    Line::from(spans).style(line.style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_splits_spans_case_insensitively() {
        let line = highlight(Line::from("an Error and error"), "error");
        let parts: Vec<&str> = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(parts, ["an ", "Error", " and ", "error"]);
        assert_eq!(line.spans[1].style.bg, Some(Color::Yellow));
    }
}
