use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::prelude::{Line, Span, Stylize};
use ratatui::widgets::{Paragraph, Wrap};
use serde_json::Value;

use crate::client::Activity;
use crate::plugins::tui::theme::{HEADER_FG, MUTED, activity_color, match_style};

fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(values) => values.iter().map(display).collect::<Vec<_>>().join(", "),
        _ => value.to_string(),
    }
}

pub fn render(frame: &mut Frame, left: Rect, event: &Activity, json: &Value) {
    let mut lines = vec![
        Line::from(Span::raw(format!(" {} ", event.kind)).style(match_style())),
        Line::from(
            Span::raw(event.text.as_str())
                .fg(activity_color(event.transition))
                .bold(),
        ),
        Line::default(),
    ];
    let parent = event.path.rsplit_once('/').map_or("", |(path, _)| path);
    let row = if parent.is_empty() {
        Some(json)
    } else {
        json.pointer(&format!("/{parent}"))
    };
    for &(label, field) in event.details {
        if let Some(value) = row.and_then(|r| r.get(field)) {
            lines.push(Line::from(vec![
                Span::raw(format!("{label:<14}")).fg(MUTED),
                Span::raw(display(value)).fg(HEADER_FG).bold(),
            ]));
        }
    }
    if lines.len() == 3 && !event.objects.is_empty() {
        let ids = event
            .objects
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(Line::from(vec![
            Span::raw("Objects       ").fg(MUTED),
            Span::raw(ids).fg(HEADER_FG),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), left);
}
