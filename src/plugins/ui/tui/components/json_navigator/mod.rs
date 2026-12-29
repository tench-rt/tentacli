use async_event_emitter::AsyncEventEmitter;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::prelude::{Color, Line, Modifier, Span, Style};
use ratatui::style::Stylize;
use ratatui::symbols::border;
use ratatui::widgets::{Block, Paragraph, Wrap};
use std::sync::Arc;

mod compact;
mod cursor;
pub mod events;
mod helpers;
mod hex;
mod matches;

use self::matches::Matches;
use crate::client::{Activity, Echo, ObjectSource};
use crate::events_runtime;
use crate::plugins::ui::tui::components::app::OutputItem;
use crate::plugins::ui::tui::components::json_navigator::cursor::JsonCursor;
use crate::plugins::ui::tui::components::json_navigator::helpers::{Scroll, json_with_highlight};
use crate::plugins::ui::tui::components::log_viewer::DetailScope;
use crate::plugins::ui::tui::components::shortcuts::{
    INSPECT, OBJECTS, Shortcut, filter, shortcut,
};
use crate::plugins::ui::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::ui::tui::settings::Settings;
use crate::plugins::ui::tui::theme::{MUTED, PIN_FG, TITLE_BG, TITLE_FG, match_style};
use crate::plugins::ui::tui::traits::{Focusable, UIComponent};

#[derive(Default)]
pub struct JsonNavigator {
    pub source: Option<ObjectSource>,
    pub filter_id: Option<u64>,
    pub activity: Option<Activity>,
    pub scope: DetailScope,
    details: compact::Details,
    matches: Matches,
    cursor: JsonCursor,
    output_item: Option<OutputItem>,
    event_system: EventSystem,
    nav_active: bool,
    json_scroll: Scroll,
    json_view: Rect,
    line_offsets: Vec<usize>,
    hex_scroll: Scroll,
    preview: Option<Viewport>,
}

struct Viewport {
    details: compact::Details,
    json_scroll: Scroll,
    json_view: Rect,
    hex_scroll: Scroll,
}

impl JsonNavigator {
    // Resizing or showing byte markers can move both scroll positions.
    // Keep only the viewport, never a copy of the selected packet.
    pub fn preview(&mut self, active: bool) {
        if active {
            let details = self.details.preview();
            self.preview = Some(Viewport {
                details: std::mem::replace(&mut self.details, details),
                json_scroll: self.json_scroll,
                json_view: self.json_view,
                hex_scroll: self.hex_scroll,
            });
        } else if let Some(view) = self.preview.take() {
            if self.json_view.width != view.json_view.width {
                self.line_offsets.clear();
            }
            self.details = view.details;
            self.json_scroll = view.json_scroll;
            self.json_view = view.json_view;
            self.hex_scroll = view.hex_scroll;
        }
    }

    pub fn activity_path(&self) -> Option<&str> {
        self.activity.as_ref().map(|event| event.path.as_str())
    }

    pub fn selected_id(&self) -> Option<u64> {
        if !self.nav_active {
            return None;
        }
        self.source?
            .selected_id(&self.cursor.origin, &self.cursor.current_path()?)
    }

    fn navigation(&self, show_hex: bool) -> Vec<Shortcut> {
        let mut keys = Vec::new();
        if self.activity.is_some() {
            keys.push(shortcut("Esc", "Back to event"));
        }
        keys.extend([
            shortcut("↑↓", "Move").explain("Move between fields"),
            shortcut("→", "Enter").explain("Enter the selected field"),
            shortcut("←", "Up/exit").explain("Parent field or log"),
            shortcut("Home/End", "First/last").explain("First or last field"),
        ]);
        if self.activity.is_some() && show_hex {
            keys.push(shortcut("PgUp/Dn", "Scroll HEX"));
        }
        keys
    }

    pub fn shortcuts(&self, show_hex: bool) -> Vec<Shortcut> {
        if self.activity.is_some() && !self.nav_active {
            return vec![
                shortcut("PgUp/Dn", "Scroll event details"),
                shortcut("→", "Inspect the event in the packet"),
                shortcut("← / Esc", "Return to Activity"),
            ];
        }
        let mut keys = self.navigation(show_hex);
        if self.source.is_some() {
            keys.push(filter(
                self.filter_id.is_some() && self.filter_id == self.selected_id(),
            ));
        }
        keys
    }

    fn controls(&self, width: u16, show_hex: bool) -> Line<'static> {
        let mut line = Line::default();
        if let Some(id) = self.selected_id() {
            let active = Some(id) == self.filter_id;
            if filter(active).append(&mut line, width) && !active {
                let id = Span::raw(format!("0x{id:08X} "));
                if line.width() + id.width() <= usize::from(width) {
                    line.spans.push(id);
                }
            }
        }
        if !self.nav_active && self.activity.is_some() && self.details.can_scroll() {
            shortcut("Shift+PgUp/Dn", "Details").append(&mut line, width);
            INSPECT.append(&mut line, width);
            OBJECTS.append(&mut line, width);
        } else if self.nav_active {
            OBJECTS.append(&mut line, width);
            for key in self.navigation(show_hex) {
                key.append(&mut line, width);
            }
        } else {
            OBJECTS.append(&mut line, width);
            INSPECT.append(&mut line, width);
        }
        line
    }

    pub fn scroll_hex(&mut self, key: KeyCode) {
        self.hex_scroll.navigate(key);
    }

    pub fn scroll_details(&mut self, key: KeyCode) {
        self.details.scroll(key == KeyCode::PageDown);
    }

    pub fn render_hex(&mut self, frame: &mut Frame, area: Rect, settings: &Settings) {
        let mut block = Block::bordered().border_set(border::ROUNDED);
        let Some(OutputItem::Packet(packet)) = &self.output_item else {
            let title = Line::from(Span::raw("HEX — disabled").dark_gray().dim()).right_aligned();
            frame.render_widget(block.title(title).dark_gray(), area);
            return;
        };
        let view = block.inner(area);
        let body = &packet.content.body;
        // Offsets above 0xffff need more than the minimum four digits.
        let offset_width = body
            .len()
            .saturating_sub(1)
            .checked_ilog(16)
            .map_or(4, |digits| (digits as usize + 1).max(4));
        let columns = [16, 8, 4, 2, 1]
            .into_iter()
            .find(|n| offset_width + 1 + n * 3 <= view.width as usize)
            .unwrap_or(1);
        let total = body.len().div_ceil(columns);
        let compact = self.activity.is_some() && !self.nav_active;
        let path = if self.nav_active {
            self.cursor.current_path()
        } else {
            self.activity_path().map(str::to_owned)
        };
        let selection = if self.nav_active
            && let Some(path) = path.as_deref()
        {
            hex::field_ranges(packet, path)
        } else {
            Vec::new()
        };
        // The compact event card points only to its own field, even when
        // other IDs in the packet match the object filter.
        let event = self.matches.event_bits.as_slice();
        let filters = if compact {
            &[][..]
        } else {
            self.matches.filter_bits.as_slice()
        };
        let first = filters
            .first()
            .into_iter()
            .chain(event)
            .min_by_key(|r| r.start);
        let active = if compact { event } else { &selection };
        let markers = settings.hex.highlight_markers
            && view.height >= 2
            && (!selection.is_empty() || first.is_some());
        let height = if markers {
            view.height / 2
        } else {
            view.height
        };
        // Scroll and page in data rows; marker lines carry no packet offsets.
        let height = height as usize;
        let mut title = Line::from(Span::raw("HEX").fg(TITLE_FG).bg(TITLE_BG).bold());
        if packet.metadata.decompressed && area.width >= 20 {
            title
                .spans
                .insert(0, Span::raw(" DECOMPRESSED ").fg(PIN_FG).bold());
        }
        if compact && total > height && area.width >= 32 {
            title.spans.insert(0, Span::raw(" PgUp/Dn ").fg(MUTED));
        }
        let remaining = (area.width as usize).saturating_sub(title.width() + 3);
        if (compact || self.nav_active)
            && let Some(hint) = hex::range_hint(packet, path.as_deref(), active, compact, remaining)
        {
            let mut line = Line::from(hint);
            if self.nav_active && active.is_empty() && first.is_some() {
                let label = if self.matches.event_bits.is_some() {
                    " Event "
                } else {
                    " Match "
                };
                if line.width() + label.len() <= remaining {
                    line.spans.push(Span::raw(label).style(match_style()));
                }
            }
            block = block.title(line);
        }
        block = block.title(title.right_aligned());
        if let [bits] = active
            && (!bits.start.is_multiple_of(8) || !bits.end.is_multiple_of(8))
            && let Some(hint) = hex::bit_hint(packet, bits, area.width)
        {
            block = block.title_bottom(hint);
        } else if markers {
            let legend = if area.width >= 38 {
                " E Event  F Filter  S Selection "
            } else {
                " E / F / S "
            };
            block = block.title_bottom(Line::from(legend).fg(PIN_FG).centered());
        }
        frame.render_widget(block, area);

        let target = if self.nav_active {
            selection.first()
        } else {
            first
        };
        let rows = target.map(|span| (span.start / 8 / columns, (span.end - 1) / 8 / columns));
        let start = self
            .hex_scroll
            .window(total, height, columns, rows, !self.nav_active);
        let in_match = self.nav_active
            && self
                .cursor
                .current_span()
                .is_some_and(|span| self.matches.contains(span));
        let rows = start..(start + height).min(total);
        let lines = hex::lines(
            packet,
            columns,
            rows,
            hex::Highlights {
                selection: &selection,
                event,
                filters,
                in_match,
                markers,
            },
        );
        frame.render_widget(Paragraph::new(lines), view);
    }

    fn leave_fields(&mut self) {
        self.nav_active = false;
        self.json_scroll = Scroll::default();
        self.hex_scroll = Scroll::default();
    }

    pub fn clear(&mut self) {
        self.preview = None;
        self.details = compact::Details::default();
        self.filter_id = None;
        self.activity = None;
        self.matches = Matches::default();
        self.cursor.reset();
        self.leave_fields();
        self.output_item = None;
        self.source = None;
    }
}

impl UIComponent for JsonNavigator {
    fn render(&mut self, frame: &mut Frame, left: Rect, settings: &Settings) {
        let path_line = if let Some(OutputItem::Packet(packet)) = &self.output_item {
            let path_title = if self.nav_active {
                self.cursor.current_path().unwrap_or("/".into()).to_string()
            } else if let Some(path) = self.activity_path() {
                format!("{} · {path}", packet.metadata.packet_name)
            } else {
                "/".to_string()
            };

            let marker = if self.nav_active && settings.general.additional_markers {
                "❯ "
            } else {
                ""
            };
            Some(Line::from(Span::styled(
                format!(" {marker}{path_title} "),
                Style::default()
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD),
            )))
        } else {
            None
        };

        let left_inner = left.inner(Margin {
            vertical: 1,
            horizontal: 1,
        });
        if let Some(event) = &self.activity
            && !self.nav_active
        {
            self.details.prepare(
                left_inner,
                event,
                &self.cursor.origin,
                self.source,
                self.scope,
            );
        }
        let controls = self.controls(left.width.saturating_sub(2), settings.layout.show_hex);
        let mut left_block = Block::bordered()
            .title_bottom(controls.centered())
            .border_set(border::ROUNDED);

        if let Some(hint) = path_line {
            left_block = left_block.title(hint.centered());
        }

        frame.render_widget(left_block, left);
        let highlight = if self.nav_active {
            self.cursor.current_span()
        } else {
            None
        };
        let in_match = highlight.is_some_and(|span| self.matches.contains(span));
        if left_inner.is_empty() {
            return;
        }
        let Some(item) = &self.output_item else {
            return;
        };

        match item {
            OutputItem::Message(msg) => {
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        msg.text.clone(),
                        Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
                    ))
                    .wrap(Wrap { trim: false }),
                    left_inner,
                );
            }
            OutputItem::Packet(_) => {
                if self.activity.is_some() && !self.nav_active {
                    self.details.render(frame);
                    return;
                }
                // A passive preview starts at the top. Each logical line needs
                // at least one row, so the rest cannot appear on this frame.
                let preview = !self.nav_active && self.matches.first_line.is_none();
                let wrap = Wrap { trim: false };
                let (json_lines, hl_range) = json_with_highlight(
                    &self.cursor.formatted,
                    highlight,
                    self.source,
                    &self.matches,
                    in_match,
                    if preview {
                        usize::from(left_inner.height)
                    } else {
                        usize::MAX
                    },
                );
                if preview {
                    frame.render_widget(Paragraph::new(json_lines).wrap(wrap), left_inner);
                    return;
                }
                // JSON spans use logical lines. Paragraph scrolls in wrapped rows.
                // Reuse the same layout until the packet or pane width changes.
                let width = left_inner.width;
                if self.json_view.width != width || self.line_offsets.is_empty() {
                    self.line_offsets.clear();
                    let mut row = 0;
                    for line in &json_lines {
                        self.line_offsets.push(row);
                        row += if line.width() <= usize::from(width) {
                            1
                        } else {
                            Paragraph::new(line.clone())
                                .wrap(wrap)
                                .line_count(width)
                                .max(1)
                        };
                    }
                    self.line_offsets.push(row);
                }
                self.json_view = left_inner;
                let total_lines = self.line_offsets[json_lines.len()];
                let view_height = left_inner.height as usize;
                let target = if self.nav_active {
                    hl_range.map(|(start, end)| {
                        let start = self.line_offsets[start];
                        let end = self.line_offsets[end + 1] - 1;
                        // Keep the surrounding packet in view for short fields.
                        // At either edge include the opening or closing delimiter.
                        let start = if start == 1 && end < view_height {
                            0
                        } else {
                            start
                        };
                        let end = if end + 2 == total_lines && end + 2 - start <= view_height {
                            end + 1
                        } else {
                            end
                        };
                        (start, end)
                    })
                } else {
                    self.matches
                        .first_line
                        .map(|line| (self.line_offsets[line], self.line_offsets[line]))
                };
                let start =
                    self.json_scroll
                        .window(total_lines, view_height, 1, target, !self.nav_active);

                let json_paragraph = Paragraph::new(json_lines)
                    .scroll((start.min(u16::MAX as usize) as u16, 0))
                    .wrap(wrap);

                frame.render_widget(json_paragraph, left_inner);
            }
        }
    }
}

impl Focusable for JsonNavigator {
    fn holds_focus(&mut self) -> bool {
        self.nav_active
    }

    fn on_focus(&mut self) {
        if self.nav_active {
            return;
        }
        self.nav_active = true;
        if let Some(event) = &self.activity {
            self.cursor.seek(&event.path);
        }
        if self.cursor.current_path().is_none() {
            self.cursor.step_forward();
        }
        // Keep the filtered record in view when entering its enclosing array.
        if self.activity.is_none() && self.filter_id.is_some() {
            self.json_scroll.hold();
            self.hex_scroll.hold();
        } else {
            self.json_scroll.reveal();
            if self.activity.is_some() || !self.hex_scroll.is_manual() {
                self.hex_scroll.reveal();
            }
        }
    }
}

impl WithEventSystem for JsonNavigator {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<KeyEvent> for JsonNavigator {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        let mut moved = false;

        match event.code {
            KeyCode::Up if self.nav_active => {
                moved = self.cursor.step_backward().is_some();
                if !moved {
                    self.json_scroll.navigate(event.code);
                    self.hex_scroll.navigate(event.code);
                }
            }
            KeyCode::Down if self.nav_active => {
                moved = self.cursor.step_down();
                if !moved {
                    self.json_scroll.navigate(event.code);
                    self.hex_scroll.navigate(event.code);
                }
            }
            KeyCode::Home | KeyCode::End if self.nav_active => {
                let last = event.code == KeyCode::End;
                self.cursor.select_root(last);
                self.json_scroll.navigate(event.code);
                self.hex_scroll.navigate(event.code);
            }
            KeyCode::Esc if self.activity.is_some() => {
                self.leave_fields();
            }
            KeyCode::Left => {
                if self.cursor.is_at_root() {
                    self.leave_fields();
                } else {
                    let before = self.cursor.state.path_len();
                    self.cursor.step_out();
                    moved = self.cursor.state.path_len() != before;
                }
            }
            KeyCode::Right => {
                self.cursor.step_into();
                moved = self.cursor.step_forward().is_some();
            }
            _ => {}
        }

        if moved {
            self.json_scroll.reveal();
            self.hex_scroll.reveal();
        }

        Ok(vec![])
    }
}

impl EventHandler<events::SetItem> for JsonNavigator {
    async fn callback(&mut self, event: events::SetItem) -> anyhow::Result<Vec<Echo>> {
        let events::SetItem(item) = event;

        self.preview = None;
        self.details = compact::Details::default();
        self.cursor.reset();
        self.leave_fields();

        self.matches = Matches::default();
        if let OutputItem::Packet(packet) = &item {
            if self.cursor.set_json(&packet.content.json).is_err() {
                self.cursor.formatted = packet.content.json.clone();
            } else if self.filter_id.is_some() || self.activity.is_some() {
                self.matches = Matches::new(
                    &self.cursor,
                    packet,
                    self.source.zip(self.filter_id),
                    self.activity_path(),
                );
            }
        }

        self.output_item = Some(item);
        self.line_offsets.clear();
        Ok(vec![])
    }
}

// impl EventHandler<events::SetItem> for JsonNavigator {
//     async fn callback(&mut self, event: events::SetItem) -> anyhow::Result<Vec<Echo>> {
//         let events::SetItem(item) = event;
//
//         if let OutputItem::Packet(packet) = &item {
//             let _ = self.iterator.set_json(&packet.content.json);
//         }
//
//         self.output_item = Some(item);
//         self.json_scroll = 0;
//         self.hex_scroll = 0;
//
//         Ok(vec![])
//     }
// }

events_runtime! {
    impl EventsRuntime for JsonNavigator {
        local_events = [KeyEvent];
        parent_events = [KeyEvent, events::SetItem];
    }
}
