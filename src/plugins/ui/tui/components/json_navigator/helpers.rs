use crossterm::event::KeyCode;
use ratatui::prelude::{Line, Span, Style, Stylize};

use super::matches::Matches;
use crate::client::ObjectSource;
use crate::plugins::ui::tui::components::json_navigator::cursor::ValueSpan;
use crate::plugins::ui::tui::theme::{
    HEADER_FG, JSON_HIGHLIGHT_BG, JSON_HIGHLIGHT_FG, RECORD_BG, focus_style, match_style,
    object_style,
};

pub fn json_with_highlight<'a>(
    json: &'a str,
    highlight: Option<ValueSpan>,
    source: Option<ObjectSource>,
    matches: &Matches,
    in_match: bool,
    max_lines: usize,
) -> (Vec<Line<'a>>, Option<(usize, usize)>) {
    let mut lines = Vec::new();
    let mut first = None;
    let mut last = None;
    let mut selection = highlight
        .map(|v| v.offset..v.offset + v.size)
        .unwrap_or_default();
    let on_id = in_match
        && matches
            .fields
            .iter()
            .any(|field| field.start <= selection.start && selection.end <= field.end);
    let selected = if in_match {
        // Keep the ID key amber while the cursor is on its value. For
        // other fields include the key so even a single zero is visible.
        if !on_id {
            let prefix = json[..selection.start]
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .trim_start();
            if prefix.starts_with('"') && prefix.ends_with(": ") {
                selection.start -= prefix.len();
            }
        }
        focus_style()
    } else {
        Style::new()
            .fg(JSON_HIGHLIGHT_FG)
            .bg(JSON_HIGHLIGHT_BG)
            .bold()
    };
    let mut fields = matches.fields.iter().peekable();
    let mut records = matches.records.iter().peekable();
    let mut start = 0;
    for (index, line) in json.lines().take(max_lines).enumerate() {
        let end = start + line.len();
        if selection.start < end && selection.end > start {
            first.get_or_insert(index);
            last = Some(index);
        }
        while records.peek().is_some_and(|r| r.end <= start) {
            records.next();
        }
        let record = records.peek().filter(|r| r.start < end);
        let style = if record.is_some() {
            Style::new().fg(HEADER_FG).bg(RECORD_BG)
        } else {
            line.trim()
                .trim_end_matches(',')
                .trim_matches('"')
                .split_once("\": \"")
                .and_then(|(key, value)| (source?.type_label)(key, value))
                .map_or_else(Style::default, |kind| object_style(kind, false))
        };

        // Split only at field and cursor edges. A parent selection must leave
        // the matching ID visible, including in compact numeric arrays.
        let mut spans = Vec::new();
        let mut pos = start;
        while pos < end {
            while fields.peek().is_some_and(|r| r.end <= pos) {
                fields.next();
            }
            let mut next = end;
            let mut current = style;
            if selection.contains(&pos) {
                next = next.min(selection.end);
                if in_match
                    || !record.is_some_and(|r| selection.start <= r.start && selection.end >= r.end)
                {
                    current = selected;
                }
            } else if selection.start > pos {
                next = next.min(selection.start);
            }
            if let Some(field) = fields.peek() {
                if field.contains(&pos) {
                    next = next.min(field.end);
                    if !on_id || !selection.contains(&pos) {
                        current = match_style();
                    }
                } else {
                    next = next.min(field.start);
                }
            }
            spans.push(Span::styled(&json[pos..next], current));
            pos = next;
        }
        lines.push(Line::from(spans));
        start = end + 1;
    }
    (lines, first.zip(last))
}

// Keep the requested position separate from the first row that fits this frame.
// In HEX the anchor is a byte offset, so resizing cannot change it by rounding.
#[derive(Clone, Copy, Default)]
pub(super) struct Scroll {
    anchor: usize,
    first: usize,
    height: usize,
    stride: usize,
    manual: bool,
}

impl Scroll {
    pub fn window(
        &mut self,
        total: usize,
        height: usize,
        stride: usize,
        target: Option<(usize, usize)>,
        center: bool,
    ) -> usize {
        let mut first = self.anchor / stride;
        if !self.manual
            && height > 0
            && let Some((start, end)) = target
        {
            let rows = end - start + 1;
            if center {
                first = start.saturating_sub(height.saturating_sub(rows) / 2);
            } else if start < first || (rows > height && start >= first.saturating_add(height)) {
                first = start;
            } else if rows <= height && end >= first.saturating_add(height) {
                first = end + 1 - height;
            }
        }
        self.stride = stride;
        self.height = height;
        self.first = first.min(total.saturating_sub(height));
        self.first
    }

    pub fn reveal(&mut self) {
        self.anchor = self.first.saturating_mul(self.stride);
        self.manual = false;
    }

    pub fn hold(&mut self) {
        self.reveal();
        self.manual = true;
    }

    pub fn is_manual(&self) -> bool {
        self.manual
    }

    pub fn navigate(&mut self, key: KeyCode) {
        self.first = match key {
            KeyCode::Up => self.first.saturating_sub(1),
            KeyCode::Down => self.first.saturating_add(1),
            KeyCode::PageUp => self.first.saturating_sub(self.height),
            KeyCode::PageDown => self.first.saturating_add(self.height),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => return,
        };
        self.anchor = self.first.saturating_mul(self.stride.max(1));
        self.manual = true;
    }
}
