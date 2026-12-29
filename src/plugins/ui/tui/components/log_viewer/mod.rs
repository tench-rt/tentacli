use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::prelude::{Color, Line, Modifier, Span, Style};
use ratatui::style::Stylize;
use ratatui::symbols::border;
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};
use std::sync::Arc;

mod activity;
mod archive;
mod history;

use self::activity::ActivityLog;
use crate::client::objects::PacketObjects;
use crate::client::{Activity, MsgType, PacketType, ServerLabel};
use crate::plugins::ui::tui::components::app::OutputItem;
use crate::plugins::ui::tui::components::list::ItemType;
use crate::plugins::ui::tui::components::objects::{Exclusions, Objects};
use crate::plugins::ui::tui::components::shortcuts::{INSPECT, Shortcut, hints, shortcut};
use crate::plugins::ui::tui::settings::Settings;
use crate::plugins::ui::tui::theme::{
    EXCLUDED_FG, HEADER_BG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, RECORD_BG, TITLE_BG, TITLE_FG,
    excluded_style, match_style,
};
use crate::plugins::ui::tui::theme::{LIST_HIGHLIGHT_BG, LIST_HIGHLIGHT_FG};
use crate::plugins::ui::tui::traits::{Focusable, UIComponent};
pub use history::TimeRange;
use history::{History, Row, time};
pub(super) use history::{ObjectTrace, ObjectWindow};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum DetailScope {
    #[default]
    Packet,
    Record,
    // The plugin supplied an alternative observation for a hidden participant.
    Fallback,
}

pub struct Selection {
    pub label: ServerLabel,
    pub item: OutputItem,
    pub activity: Option<Activity>,
    pub scope: DetailScope,
}

pub struct LogViewer {
    pub history: History,
    activity: ActivityLog,
}

impl Default for LogViewer {
    fn default() -> Self {
        Self {
            history: History::default(),
            activity: ActivityLog::new(),
        }
    }
}

impl LogViewer {
    pub(super) fn object_history(&self, range: TimeRange) -> history::ObjectHistory {
        self.history.object_history(range, self.activity.decoder())
    }

    pub fn can_toggle(&self) -> bool {
        self.activity.available
    }

    pub fn in_activity(&self) -> bool {
        self.activity.enabled
    }

    pub fn toggle(&mut self) -> Option<usize> {
        self.activity.enabled = !self.activity.enabled;
        self.selected()
    }

    pub fn selected(&mut self) -> Option<usize> {
        self.history
            .selected(self.activity.enabled as usize, &self.activity)
            .map(|key| key.packet)
    }

    pub fn details(&mut self, index: usize) -> Option<Selection> {
        let key = self
            .history
            .selected(self.activity.enabled as usize, &self.activity)?;
        if key.packet != index {
            return None;
        }
        self.history.details(key, &self.activity)
    }

    pub fn set_exclusions(&mut self, rules: Arc<Exclusions>) {
        let mut query = self.history.query.clone();
        query.exclusions = rules;
        self.history.filter(query, &self.activity, true);
    }

    pub fn filter_target(&self) -> Option<(ServerLabel, u64)> {
        self.history.query.target
    }

    pub fn jump(&mut self, timestamp: i64) -> Result<Option<usize>, &'static str> {
        self.history
            .jump(self.activity.enabled as usize, timestamp, &self.activity)?;
        Ok(self.selected())
    }

    pub fn set_range(&mut self, range: Option<TimeRange>) -> Option<usize> {
        let mut query = self.history.query.clone();
        query.range = range;
        self.history.filter(query, &self.activity, false);
        self.selected()
    }

    pub fn filter(&mut self, target: Option<(ServerLabel, u64)>) -> Option<usize> {
        let mut query = self.history.query.clone();
        query.target = target;
        self.history.filter(query, &self.activity, false);
        self.selected()
    }

    pub fn pause(&mut self) {
        self.history.pause(self.activity.enabled as usize);
    }

    pub fn navigate(&mut self, code: KeyCode) -> bool {
        self.history
            .navigate(self.activity.enabled as usize, code, &self.activity)
    }

    pub fn poll(&mut self) -> bool {
        self.history.poll(self.activity.enabled as usize)
    }

    pub async fn push(
        &mut self,
        objects: &mut Objects,
        label: ServerLabel,
        timestamp: i64,
        item: OutputItem,
        frame: Option<PacketObjects>,
    ) -> bool {
        let mut ids = Vec::new();
        let mut states = Vec::new();
        let mut events = Vec::new();
        let mut named = false;
        if let OutputItem::Packet(packet) = &item {
            let captured = if let Some(frame) = frame {
                ids = frame.ids;
                states = self.history.states(frame.states);
                Some(frame.activity)
            } else if let Some(source) = objects.source(label)
                && let Ok(json) = serde_json::from_str(&packet.content.json)
            {
                ids = source.references(&json);
                None
            } else {
                None
            };
            let projected = self.activity.push(label, packet, captured);
            named = self.history.identify(label, &projected);
            events = projected.events;
            if !events.is_empty() {
                let time = time(timestamp);
                for event in &events {
                    objects.record(label, &time, event);
                }
            }
        }
        let row = Row {
            label,
            timestamp,
            item,
            ids,
            events,
            states,
        };
        self.history.push(row, self.activity.enabled as usize).await
            || (named && self.in_activity())
    }

    pub fn shortcuts(&self, show_hex: bool) -> Vec<Shortcut> {
        let mut keys = Vec::new();
        if self.can_toggle() {
            keys.push(if self.in_activity() {
                shortcut("A", "Packets").explain("Switch to packets")
            } else {
                shortcut("A", "Activity").explain("Switch to Activity")
            });
        }
        if self.history.query.range.is_some() {
            keys.push(shortcut("Esc", "Clear time").explain("Clear the time range"));
        } else if self.filter_target().is_some() {
            keys.push(shortcut("Esc", "Clear filter"));
        }
        keys.extend([
            shortcut("↑↓", "Browse").explain("Previous or next entry"),
            shortcut("T", "Time").explain("Jump to a time or filter by range"),
            shortcut("Home/End", "First/last").explain("First entry or follow latest"),
            if show_hex {
                INSPECT
            } else {
                INSPECT.explain("Inspect JSON")
            }
            .hint_if(false),
        ]);
        if self.in_activity() {
            keys.insert(
                1,
                shortcut("Enter", "Expand/fold").explain("Group by action, then by object"),
            );
            keys.push(shortcut("←", "Parent").explain("Return to the parent or fold this group"));
            if show_hex {
                keys.insert(
                    3,
                    shortcut("PgUp/Dn", "Scroll HEX").explain("Scroll HEX when visible"),
                );
            }
            if let Some(subject) = self.history.group_subject() {
                keys.insert(
                    2,
                    super::shortcuts::filter(self.filter_target() == Some(subject)),
                );
            }
            keys.push(shortcut("Shift+PgUp/Dn", "Scroll details").hint_if(false));
        }
        if self.filter_target().is_none() && self.history.query.range.is_none() {
            keys.push(shortcut("Esc", "Resume auto-scroll").hint_if(false));
        }
        keys
    }

    fn format_count(&self, key: ItemType) -> String {
        let value = *self.history.counter.get(&key).unwrap_or(&0);
        match value {
            1_000_000_000.. => format!("{:.1}B", value as f64 / 1_000_000_000.0),
            1_000_000.. => format!("{:.1}M", value as f64 / 1_000_000.0),
            1_000.. => format!("{:.1}k", value as f64 / 1_000.0),
            _ => value.to_string(),
        }
    }

    fn make_item(
        item_type: ItemType,
        text: String,
        local_time: Option<String>,
    ) -> ListItem<'static> {
        let (prefix, short, color) = match item_type {
            ItemType::Message(MsgType::Success) => ("[DONE]:", "✓", Color::Green),
            ItemType::Message(MsgType::Error) => ("[FAIL]:", "!", Color::Red),
            ItemType::Message(MsgType::Info) => ("[INFO]:", "i", Color::Gray),
            ItemType::Packet(PacketType::Incoming) => ("[RECV]:", "↓", Color::Magenta),
            ItemType::Packet(PacketType::Outgoing) => ("[SEND]:", "↑", Color::LightBlue),
        };
        let prefix = if local_time.is_none() { short } else { prefix };

        ListItem::new(Line::from(vec![
            Span::styled(
                local_time.unwrap_or_default(),
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{prefix} {text}"),
                Style::new().fg(color).add_modifier(Modifier::BOLD),
            ),
        ]))
    }
}

impl UIComponent for LogViewer {
    fn render(&mut self, frame: &mut Frame, top: Rect, settings: &Settings) {
        let activity = self.activity.enabled;
        let count = self.history.count(activity as usize);
        let unit = match (activity, count) {
            (true, 1) => "event",
            (true, _) => "events",
            (false, 1) => "packet",
            (false, _) => "packets",
        };
        let mut title = if let Some(range) = self.history.query.range {
            let width = top.width.saturating_sub(2) as usize;
            let target = self.filter_target().map(|(_, id)| format!(" 0x{id:08X} "));
            let available = width.saturating_sub(target.as_ref().map_or(0, String::len));
            let time = if available >= 29 {
                format!(" {} ", range.label(false))
            } else {
                " TIME ".to_owned()
            };
            let mut line = Line::from(Span::raw(time).fg(PANEL_BG).bg(PIN_FG).bold());
            if let Some(id) = target {
                let badge = if id.len() + line.width() <= width {
                    id
                } else {
                    " ID ".into()
                };
                line.push_span(Span::styled(badge, match_style()));
            }
            let summary = format!(" {count} {unit} ");
            if line.width() + summary.len() <= width {
                line.push_span(Span::raw(summary).fg(PIN_FG).bg(HEADER_BG));
            }
            line
        } else if let Some((label, id)) = self.filter_target() {
            let details = if top.width > 47 {
                format!(" · {} · {count} {unit} ", label)
            } else {
                format!(" · {count} {unit} ")
            };
            Line::from(vec![
                Span::styled(format!(" FILTER  0x{:08X} ", id), match_style()),
                Span::raw(details).fg(MATCH_BG).bg(RECORD_BG).bold(),
            ])
            .left_aligned()
        } else if activity {
            Line::from(vec![
                Span::raw(" ACTIVITY ").fg(PANEL_BG).bg(PIN_FG).bold(),
                Span::raw(format!(" {count} {unit} "))
                    .fg(PIN_FG)
                    .bg(HEADER_BG),
            ])
            .left_aligned()
        } else if self.can_toggle() {
            Line::from(Span::raw(" PACKETS ").fg(TITLE_FG).bg(TITLE_BG).bold()).left_aligned()
        } else {
            Line::from(Span::raw("LOG OUTPUT").fg(TITLE_FG).bg(TITLE_BG).bold()).right_aligned()
        };

        if activity && !self.history.query.exclusions.is_empty() {
            let count = self.history.query.exclusions.len();
            let label = if title.width() + 26 < top.width.into() {
                format!(" {count} excluded · O then E ")
            } else {
                format!(" −{count} ")
            };
            title.spans.push(Span::styled(label, excluded_style(true)));
        }

        if self.history.searching() {
            title
                .spans
                .push(Span::raw(" Searching older pages… ").fg(MUTED));
        }

        let instructions = hints(
            self.shortcuts(settings.layout.show_hex),
            top.width.saturating_sub(2),
        );
        let block = Block::bordered()
            .title(title)
            .title_bottom(instructions)
            .border_set(border::ROUNDED);

        frame.render_widget(block, top);

        let mut area = top.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        if activity && area.height > 1 {
            let rates = self.activity.rates();
            if !rates.is_empty() {
                area.height -= 1;
                let footer = Rect::new(area.x, area.bottom(), area.width, 1);
                let prefix = if area.width > 46 { " Traffic · " } else { " " };
                frame.render_widget(
                    Paragraph::new(format!("{prefix}{rates}"))
                        .fg(MUTED)
                        .bg(PANEL_BG),
                    footer,
                );
            }
        }
        if count == 0
            && (self.filter_target().is_some() || self.history.query.range.is_some() || activity)
        {
            let text = if self.history.query.range.is_some() && self.history.searching() {
                Span::raw("Searching older pages…").fg(MUTED)
            } else if self.history.query.range.is_some() {
                Span::raw(format!("No matching {unit} in this time range")).fg(MUTED)
            } else if activity && !self.history.query.exclusions.is_empty() {
                Span::raw("No visible events · O then E to review exclusions").fg(EXCLUDED_FG)
            } else if self.filter_target().is_some() {
                Span::raw(format!("No matching {unit} yet")).fg(MUTED)
            } else {
                Span::raw("Waiting for events…").fg(MUTED)
            };
            frame.render_widget(Paragraph::new(text), area);
        } else {
            let (items, selected) = self.history.window(
                activity as usize,
                area.height as usize,
                area.width < 42,
                &self.activity,
            );
            let mut list = List::new(items).highlight_style(
                Style::new()
                    .fg(LIST_HIGHLIGHT_FG)
                    .bg(LIST_HIGHLIGHT_BG)
                    .bold(),
            );
            if settings.general.additional_markers {
                list = list.highlight_symbol("❯ ");
            }
            frame.render_stateful_widget(
                list,
                area,
                &mut ListState::default().with_selected(selected),
            );
        }
    }
}

impl LogViewer {
    pub fn render_stats(&self, frame: &mut Frame, bottom: Rect) {
        let title = Line::from(
            Span::raw("STATS")
                .fg(TITLE_FG)
                .bg(TITLE_BG)
                .add_modifier(Modifier::BOLD),
        );

        let block = Block::bordered()
            .title(title.right_aligned())
            .border_set(border::ROUNDED);

        let (done, fail, debg, recv, sent) = (
            self.format_count(ItemType::Message(MsgType::Success)),
            self.format_count(ItemType::Message(MsgType::Error)),
            self.format_count(ItemType::Message(MsgType::Info)),
            self.format_count(ItemType::Packet(PacketType::Incoming)),
            self.format_count(ItemType::Packet(PacketType::Outgoing)),
        );

        let mut line = Line::from(vec![
            Span::styled(format!("[DONE]:{done} "), Style::new().fg(Color::Green)),
            Span::styled(format!("[FAIL]:{fail} "), Style::new().fg(Color::Red)),
            Span::styled(format!("[INFO]:{debg} "), Style::new().fg(Color::Gray)),
            Span::styled(format!("[RECV]:{recv} "), Style::new().fg(Color::Magenta)),
            Span::styled(format!("[SENT]:{sent}"), Style::new().fg(Color::LightBlue)),
        ]);
        let width = usize::from(block.inner(bottom).width);
        if line.width() > width {
            line = Line::default();
            for (symbol, count, color) in [
                ("↓", recv, Color::Magenta),
                ("↑", sent, Color::LightBlue),
                ("!", fail, Color::Red),
                ("✓", done, Color::Green),
                ("i", debg, Color::Gray),
            ] {
                let counter = Span::raw(format!("{symbol}{count} ")).fg(color);
                if line.width() + counter.width() > width {
                    break;
                }
                line.push_span(counter);
            }
        }
        frame.render_widget(Paragraph::new(line).block(block), bottom);
    }
}

impl Focusable for LogViewer {}
