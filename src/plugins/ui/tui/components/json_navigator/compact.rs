use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::prelude::{Line, Span, Stylize};
use ratatui::widgets::{Paragraph, Wrap};
use serde_json::Value;

use super::super::log_viewer::DetailScope;
use crate::client::{Activity, ObjectSource};
use crate::plugins::ui::tui::theme::{HEADER_FG, MUTED, activity_color, match_style};

const WRAP: Wrap = Wrap { trim: false };

fn display(value: &Value, field: &str, names: &Value, source: Option<ObjectSource>) -> String {
    match value {
        Value::String(s) if !s.is_empty() && !s.contains(char::is_control) => s.clone(),
        Value::Array(values) if !values.is_empty() => values
            .iter()
            .map(|v| display(v, field, names, source))
            .collect::<Vec<_>>()
            .join(", "),
        // A spell, amount or slot can have the same number as a player.
        Value::Number(n) => {
            if let Some(id) = n.as_u64()
                && source.is_some_and(|s| (s.is_id)(field, id))
                && let Some(name) = names.get(id.to_string()).and_then(Value::as_str)
            {
                format!("{name} ({id})")
            } else {
                n.to_string()
            }
        }
        _ => value.to_string(),
    }
}

fn label(key: &str) -> String {
    let mut name = key.replace('_', " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

// Paging counts wrapped rows. Resizing must keep the same logical field at
// the top, even if the rows above it now wrap differently.
#[derive(Clone, Copy)]
enum Start {
    Row(usize),
    Field { index: usize, crop: u16 },
}

impl Default for Start {
    fn default() -> Self {
        Self::Row(0)
    }
}

#[derive(Default)]
pub struct Details {
    start: Start,
    page: Option<Page>,
}

impl Details {
    pub fn preview(&self) -> Self {
        Self {
            start: self.start,
            page: None,
        }
    }

    pub fn scroll(&mut self, down: bool) {
        let Some(page) = &self.page else { return };
        let height = usize::from(page.area.height);
        if down && page.more {
            self.start = Start::Row(page.top + height);
        } else if !down && page.top > 0 {
            self.start = Start::Row(page.top.saturating_sub(height));
        } else {
            return;
        }
        self.page = None;
    }

    pub fn can_scroll(&self) -> bool {
        self.page.as_ref().is_some_and(|p| p.top > 0 || p.more)
    }

    pub fn prepare(
        &mut self,
        area: Rect,
        event: &Activity,
        json: &Value,
        source: Option<ObjectSource>,
        scope: DetailScope,
    ) {
        if area.is_empty() {
            self.page = None;
            return;
        }
        if self.page.as_ref().is_some_and(|page| page.area == area) {
            return;
        }
        let mut page = Page::new(area, self.start);
        page.fill(event, json, source, scope);
        if matches!(self.start, Start::Row(_)) {
            self.start = Start::Field {
                index: page.first,
                crop: page.crop,
            };
        }
        self.page = Some(page);
    }

    pub fn render(&self, frame: &mut Frame) {
        let Some(page) = &self.page else { return };
        frame.render_widget(
            Paragraph::new(page.lines.clone())
                .wrap(WRAP)
                .scroll((page.crop, 0)),
            page.area,
        );
    }
}

// Build just the visible rows. A world snapshot can contain thousands of
// unrelated records, and one selected event can stay on screen for many frames.
struct Page {
    area: Rect,
    start: Start,
    first: usize,
    top: usize,
    crop: u16,
    remaining: usize,
    more: bool,
    lines: Vec<Line<'static>>,
}

impl Page {
    fn new(area: Rect, start: Start) -> Self {
        Self {
            area,
            start,
            first: 0,
            top: 0,
            crop: 0,
            remaining: usize::from(area.height),
            more: false,
            lines: Vec::new(),
        }
    }

    fn line(&mut self, line: Line<'static>) {
        if self.remaining == 0 {
            self.more = true;
            return;
        }
        let height = if line.width() <= usize::from(self.area.width) {
            1
        } else {
            Paragraph::new(line.clone())
                .wrap(WRAP)
                .line_count(self.area.width)
                .max(1)
        };
        let mut visible = height;
        if self.lines.is_empty() {
            let skip = match self.start {
                Start::Row(row) => row.saturating_sub(self.top),
                Start::Field { index, .. } if self.first < index => height,
                Start::Field { crop, .. } => usize::from(crop).min(height - 1),
            };
            if skip >= height {
                self.top += height;
                self.first += 1;
                return;
            }
            self.crop = skip.min(u16::MAX as usize) as u16;
            self.top += skip;
            visible -= skip;
        }
        self.more = visible > self.remaining;
        self.remaining = self.remaining.saturating_sub(visible);
        self.lines.push(line);
    }

    fn field(&mut self, name: &str, value: String) {
        let width = 14.max(name.chars().count() + 1);
        self.line(Line::from(vec![
            Span::raw(format!("{name:<width$}")).fg(MUTED),
            Span::raw(value).fg(HEADER_FG).bold(),
        ]));
    }

    fn fill(
        &mut self,
        event: &Activity,
        json: &Value,
        source: Option<ObjectSource>,
        scope: DetailScope,
    ) {
        self.line(Line::from(
            Span::raw(format!(" {} ", event.kind)).style(match_style()),
        ));
        self.line(Line::from(
            Span::raw(event.text.clone())
                .fg(activity_color(event.transition))
                .bold(),
        ));
        self.line(Line::default());

        let row = event
            .path
            .rsplit_once('/')
            .and_then(|(parent, _)| json.pointer(&format!("/{parent}")))
            .unwrap_or(json);
        let mut fields = Fields {
            page: self,
            names: &json["object_names"],
            source,
            shown: Vec::new(),
        };
        // The plugin chooses the first rows and their captions. Compare the
        // actual JSON nodes, since different fields can have identical values.
        for &(name, path) in event.details {
            let value = if path.starts_with('/') {
                json.pointer(path)
            } else if path.contains('/') {
                row.pointer(&format!("/{path}"))
            } else {
                row.get(path)
            };
            if let Some(value) = value
                && !value.is_null()
                && !value.as_array().is_some_and(Vec::is_empty)
                && !fields.shown(value)
            {
                fields.value(name, path.rsplit('/').next().unwrap_or(path), value, 0);
                fields.shown.push(value);
            }
        }
        if fields.shown.is_empty() && !event.objects.is_empty() {
            fields.page.field(
                "Objects",
                event
                    .objects
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        if scope == DetailScope::Fallback || json.is_null() {
            return;
        }
        fields.children(row, 0);
        if !std::ptr::eq(row, json) && !fields.page.more {
            fields.shown.push(row);
            fields
                .page
                .line(Line::from(Span::raw("Packet").fg(MUTED).bold()));
            fields.children_if(json, 0, scope == DetailScope::Record);
        }
    }
}

struct Fields<'a, 'p> {
    page: &'p mut Page,
    names: &'a Value,
    source: Option<ObjectSource>,
    shown: Vec<&'a Value>,
}

impl Fields<'_, '_> {
    fn shown(&self, value: &Value) -> bool {
        self.shown.iter().any(|seen| std::ptr::eq(*seen, value))
    }

    fn children(&mut self, node: &Value, depth: usize) {
        self.children_if(node, depth, false);
    }

    fn children_if(&mut self, node: &Value, depth: usize, header_only: bool) {
        match node {
            Value::Object(map) if !map.is_empty() => {
                for (key, value) in map {
                    if self.page.more {
                        break;
                    }
                    if self.shown(value) || (header_only && (value.is_array() || value.is_object()))
                    {
                        continue;
                    }
                    self.value(&label(key), key, value, depth);
                }
            }
            Value::Array(items) if !items.is_empty() => {
                if header_only {
                    return;
                }
                for (i, value) in items.iter().enumerate() {
                    if self.page.more {
                        break;
                    }
                    if !self.shown(value) {
                        self.value(&format!("[{i}]"), "", value, depth);
                    }
                }
            }
            _ => self.page.field("Value", node.to_string()),
        }
    }

    fn value(&mut self, name: &str, key: &str, value: &Value, depth: usize) {
        if self.page.more {
            return;
        }
        let name = format!("{}{name}", "  ".repeat(depth));
        let group = match value {
            Value::Object(map) => !map.is_empty(),
            Value::Array(values) => values.iter().any(|v| v.is_object() || v.is_array()),
            _ => false,
        };
        if group {
            self.page.line(Line::from(Span::raw(name).fg(MUTED).bold()));
            self.children(value, depth + 1);
        } else {
            self.page
                .field(&name, display(value, key, self.names, self.source));
        }
    }
}
