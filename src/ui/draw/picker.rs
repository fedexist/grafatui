use crate::app::DashboardView;
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Clear, Paragraph},
};

pub(super) fn draw(frame: &mut Frame, view: &DashboardView<'_>, size: Rect) {
    let area = size.centered(
        Constraint::Length(58.min(size.width.saturating_sub(2))),
        Constraint::Length(14.min(size.height.saturating_sub(2))),
    );
    let style = Style::default().fg(view.theme.border_selected);
    let block = Block::default()
        .title(" Variables ")
        .borders(Borders::ALL)
        .border_style(style);
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    let Some(field) = view.picker.field() else {
        frame.render_widget(Paragraph::new("No editable variables · Esc close"), inner);
        return;
    };
    let [header, filter, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let hint = if field.multi { "  Space toggle" } else { "" };
    frame.render_widget(
        Paragraph::new(format!("← {} →{hint}", field.name))
            .fg(view.theme.title)
            .bold(),
        header,
    );
    frame.render_widget(Paragraph::new(format!("Filter: {}", field.filter)), filter);
    frame.render_widget(
        Paragraph::new("↑↓ move  Enter apply  Esc cancel").fg(view.theme.title),
        footer,
    );
    if field.visible.is_empty() {
        frame.render_widget(
            Paragraph::new(if field.options.is_empty() {
                "No options available"
            } else {
                "No matches"
            }),
            body,
        );
        return;
    }
    let start = (field.cursor + 1).saturating_sub(body.height as usize);
    let rows = field
        .visible
        .iter()
        .enumerate()
        .skip(start)
        .take(body.height as usize)
        .map(|(i, option)| {
            let option = &field.options[*option];
            let mark = if field.multi {
                if field.selected.contains(&option.value) {
                    "[x] "
                } else {
                    "[ ] "
                }
            } else {
                ""
            };
            let label = format!("{mark}{}", option.text);
            if i == field.cursor {
                Line::styled(format!("› {label}"), style.bold())
            } else {
                Line::raw(format!("  {label}"))
            }
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(rows), body);
}
