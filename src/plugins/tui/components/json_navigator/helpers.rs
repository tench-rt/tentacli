use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use serde_json::Value;
use std::collections::HashMap;

use super::matches::Matches;
use crate::client::{MetadataValue, ObjectSource};
use crate::plugins::tui::components::json_navigator::cursor::ValueSpan;
use crate::plugins::tui::theme::{
    HEADER_FG, HEX_HIGHLIGHT_BG, HEX_HIGHLIGHT_FG, JSON_HIGHLIGHT_BG, JSON_HIGHLIGHT_FG, RECORD_BG,
    focus_style, match_style, object_style,
};

pub fn format_value(value: &Value, indent: usize) -> String {
    let pad = "  ".repeat(indent);

    match value {
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".to_string();
            }

            let mut out = String::from("{\n");
            let len = map.len();

            for (i, (k, v)) in map.iter().enumerate() {
                out.push_str(&format!(
                    "{}  \"{}\": {}",
                    pad,
                    k,
                    format_value(v, indent + 1)
                ));
                if i + 1 < len {
                    out.push(',');
                }
                out.push('\n');
            }

            out.push_str(&format!("{pad}}}"));
            out
        }

        Value::Array(arr) => {
            if arr.is_empty() {
                return "[]".to_string();
            }

            if arr.iter().all(|v| v.is_number() || v.is_boolean()) {
                format_array(arr, indent)
            } else {
                let mut out = String::from("[\n");
                let len = arr.len();

                for (i, v) in arr.iter().enumerate() {
                    out.push_str(&format!("{}  {}", pad, format_value(v, indent + 1)));
                    if i + 1 < len {
                        out.push(',');
                    }
                    out.push('\n');
                }

                out.push_str(&format!("{pad}]"));
                out
            }
        }

        _ => serde_json::to_string(value).unwrap_or_default(),
    }
}

fn format_array(arr: &[Value], indent: usize) -> String {
    const PER_LINE: usize = 8;

    let pad = "  ".repeat(indent);
    let mut out = String::from("[\n");

    for (i, chunk) in arr.chunks(PER_LINE).enumerate() {
        out.push_str(&format!(
            "{}  {}",
            pad,
            chunk
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));

        if i + 1 < arr.len().div_ceil(PER_LINE) {
            out.push(',');
        }
        out.push('\n');
    }

    out.push_str(&format!("{pad}]"));
    out
}

pub fn hex_with_highlight<'a>(
    data: &'a [u8],
    columns: usize,
    offset: Option<&MetadataValue>,
    matches: &Matches,
    in_match: bool,
) -> Vec<Line<'a>> {
    let selection = offset
        .map(|v| v.offset..v.offset + v.size)
        .unwrap_or_default();
    let selected = if in_match {
        focus_style()
    } else {
        Style::new()
            .fg(HEX_HIGHLIGHT_FG)
            .bg(HEX_HIGHLIGHT_BG)
            .bold()
    };
    let normal = Style::new().fg(Color::LightCyan);
    let mut ranges = matches.bytes.iter().peekable();
    let mut lines = Vec::new();
    for (line_idx, chunk) in data.chunks(columns).enumerate() {
        let start = line_idx * columns;
        let mut spans = vec![Span::styled(
            format!("{start:04x}: "),
            Style::new().fg(Color::Gray).bold(),
        )];
        for (i, byte) in chunk.iter().enumerate() {
            let pos = start + i;
            while ranges.peek().is_some_and(|r| r.end <= pos) {
                ranges.next();
            }
            let hit = ranges
                .peek()
                .copied()
                .filter(|r| r.contains(&pos) && !(in_match && **r == selection));
            let style = if hit.is_some() {
                match_style()
            } else if selection.contains(&pos) {
                selected
            } else {
                normal
            };
            if i > 0 {
                let space = if hit.is_some_and(|r| r.start < pos) {
                    match_style()
                } else if selection.contains(&pos) && selection.start < pos {
                    selected
                } else {
                    Style::default()
                };
                spans.push(Span::styled(" ", space));
            }
            spans.push(Span::styled(format!("{byte:02x}"), style));
        }
        lines.push(Line::from(spans));
    }
    lines
}

pub fn aggregate_field_span(
    offsets: &HashMap<String, MetadataValue>,
    path: &str,
) -> Option<MetadataValue> {
    let prefix = if path.is_empty() {
        "/".to_string()
    } else {
        format!("{}/", path)
    };

    let mut min_offset: Option<usize> = None;
    let mut max_end: Option<usize> = None;

    for (k, v) in offsets {
        if k.starts_with(&prefix) {
            let start = v.offset;
            let end = v.offset + v.size;

            min_offset = Some(min_offset.map_or(start, |m| m.min(start)));
            max_end = Some(max_end.map_or(end, |m| m.max(end)));
        }
    }

    match (min_offset, max_end) {
        (Some(start), Some(end)) if end > start => Some(MetadataValue {
            offset: start,
            size: end - start,
        }),
        _ => None,
    }
}

pub fn json_with_highlight<'a>(
    json: &'a str,
    highlight: Option<ValueSpan>,
    source: Option<ObjectSource>,
    matches: &Matches,
    in_match: bool,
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
    for (index, line) in json.lines().enumerate() {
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

pub fn ensure_visible(scroll: &mut u16, start: usize, end: usize, view_height: usize) {
    if view_height == 0 {
        return;
    }

    let scroll_usize = *scroll as usize;

    let span_h = end.saturating_sub(start) + 1;
    if span_h > view_height {
        if start < scroll_usize || start >= scroll_usize + view_height {
            *scroll = start as u16;
        }
        return;
    }

    if start < scroll_usize {
        *scroll = start as u16;
    } else if end >= scroll_usize + view_height {
        *scroll = (end + 1 - view_height) as u16;
    }
}

pub fn clamp_scroll(scroll: &mut u16, node_start: usize, node_end: usize, view_height: usize) {
    if view_height == 0 {
        return;
    }

    let min = node_start;
    let max = node_end.saturating_sub(view_height.saturating_sub(1));

    let max = max.max(min);

    let s = *scroll as usize;
    let clamped = s.clamp(min, max);

    *scroll = clamped as u16;
}
