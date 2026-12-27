use async_event_emitter::AsyncEventEmitter;
use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::prelude::{Color, Line, Modifier, Span, Style};
use ratatui::style::Stylize;
use ratatui::symbols::border;
use ratatui::widgets::{Block, ListItem, Paragraph};
use std::sync::Arc;

mod activity;
pub mod events;

use self::activity::ActivityLog;
pub use self::activity::Link;
use crate::client::{Activity, Echo, MsgType, ObjectSource, PacketType, ServerLabel};
use crate::events_runtime;
use crate::plugins::tui::components::app::OutputItem;
use crate::plugins::tui::components::app::events::OutputEvent;
use crate::plugins::tui::components::list::{self, ItemType, StyledList};
use crate::plugins::tui::components::objects::Exclusions;
use crate::plugins::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::tui::layout::{Values, split_vertical};
use crate::plugins::tui::theme::{
    EXCLUDED_FG, HEADER_BG, KEY_BTN_BG, KEY_BTN_FG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, RECORD_BG,
    TITLE_BG, TITLE_FG, excluded_style, match_style,
};
use crate::plugins::tui::traits::{Focusable, UIComponent};

const STATS_BLOCK_HEIGHT: u16 = 3;

pub struct LogViewer {
    list: StyledList,
    events: StyledList,
    activity: ActivityLog,
    event_system: EventSystem,
    filter: Option<Filter>,
}

struct Filter {
    label: ServerLabel,
    id: u64,
    decimal: String,
    source: ObjectSource,
}

impl Filter {
    fn matches(&self, label: &str, item: &OutputItem) -> bool {
        let OutputItem::Packet(packet) = item else {
            return false;
        };
        let raw = &packet.content.json;
        // Most packets can be ruled out without parsing their JSON.
        label == self.label
            && raw.contains(&self.decimal)
            && serde_json::from_str(raw).is_ok_and(|value| self.source.mentions(&value, self.id))
    }
}

impl Default for LogViewer {
    fn default() -> Self {
        let mut list = StyledList::default();
        list.autoscroll(true);
        let mut events = StyledList::default();
        events.autoscroll(true);

        Self {
            list,
            events,
            activity: ActivityLog::new(),
            event_system: EventSystem::default(),
            filter: None,
        }
    }
}

impl LogViewer {
    fn active_list(&mut self) -> &mut StyledList {
        if self.activity.enabled {
            &mut self.events
        } else {
            &mut self.list
        }
    }

    pub fn can_toggle(&self) -> bool {
        self.activity.available
    }

    pub fn toggle(&mut self) -> Option<usize> {
        self.activity.enabled = !self.activity.enabled;
        self.selected()
    }

    pub fn selected(&self) -> Option<usize> {
        if self.activity.enabled {
            let index = self.events.selected()?[0];
            Some(self.activity.links[index].packet)
        } else {
            Some(self.list.selected()?[0])
        }
    }

    pub fn activity(&self, packet: usize) -> Option<&Activity> {
        if !self.activity.enabled {
            return None;
        }
        let link = &self.activity.links[self.events.selected()?[0]];
        if link.packet != packet {
            return None;
        }
        link.visible_event(&self.activity.exclusions)
    }

    pub fn activities(&self) -> &[Link] {
        &self.activity.links
    }

    pub fn in_activity(&self) -> bool {
        self.activity.enabled
    }

    pub fn set_exclusions(&mut self, rules: Arc<Exclusions>) {
        self.activity.exclusions = rules;
        self.filter_events(true);
    }

    pub fn filter_target(&self) -> Option<(ServerLabel, u64)> {
        self.filter.as_ref().map(|filter| (filter.label, filter.id))
    }

    pub fn filter(
        &mut self,
        target: Option<(ServerLabel, u64, ObjectSource)>,
        items: &[(ServerLabel, OutputItem)],
    ) -> Option<usize> {
        self.filter = target.map(|(label, id, source)| Filter {
            label,
            id,
            source,
            decimal: id.to_string(),
        });
        let indices = self.filter.as_ref().map(|filter| {
            items
                .iter()
                .enumerate()
                .filter_map(|(i, (label, item))| filter.matches(label, item).then_some(i))
                .collect()
        });
        self.list.filter(indices);
        self.filter_events(false);
        self.selected()
    }

    fn filter_events(&mut self, exclusions_changed: bool) {
        let target = self.filter_target();
        let rules = &self.activity.exclusions;
        let mut events = (target.is_some() || !rules.is_empty()).then(Vec::new);
        if exclusions_changed || events.is_some() {
            for (index, link) in self.activity.links.iter().enumerate() {
                let Some(event) = link.visible_event(rules) else {
                    continue;
                };
                // Refresh the wording even for rows outside the current ID filter.
                if exclusions_changed && link.event.fallback.is_some() {
                    self.events.replace_item(index, link.item(event));
                }
                if let Some(visible) = &mut events
                    && link.matches(event, target)
                {
                    visible.push(index);
                }
            }
        }
        let live = exclusions_changed && self.events.is_autoscrolling();
        self.events.filter(events);
        if live {
            self.events.autoscroll(true);
        }
    }

    fn format_count(&self, key: ItemType) -> String {
        let value = *self.list.counter.get(&key).unwrap_or(&0);
        match value {
            1_000_000_000.. => format!("{:.1}B", value as f64 / 1_000_000_000.0),
            1_000_000.. => format!("{:.1}M", value as f64 / 1_000_000.0),
            1_000.. => format!("{:.1}k", value as f64 / 1_000.0),
            _ => value.to_string(),
        }
    }

    fn make_item(item_type: ItemType, text: String, local_time: String) -> ListItem<'static> {
        let text = match item_type {
            ItemType::Message(MsgType::Success) => format!("[DONE]: {text}"),
            ItemType::Message(MsgType::Error) => format!("[FAIL]: {text}"),
            ItemType::Message(MsgType::Info) => format!("[INFO]: {text}"),
            ItemType::Packet(PacketType::Incoming) => format!("[RECV]: {text}"),
            ItemType::Packet(PacketType::Outgoing) => format!("[SEND]: {text}"),
        };

        ListItem::new(Line::from(vec![
            Span::styled(
                local_time,
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                text,
                Style::new()
                    .fg(match item_type {
                        ItemType::Message(MsgType::Success) => Color::Green,
                        ItemType::Message(MsgType::Error) => Color::Red,
                        ItemType::Message(MsgType::Info) => Color::Gray,
                        ItemType::Packet(PacketType::Incoming) => Color::Magenta,
                        ItemType::Packet(PacketType::Outgoing) => Color::LightBlue,
                    })
                    .add_modifier(Modifier::BOLD),
            ),
        ]))
    }
}

impl UIComponent for LogViewer {
    fn render(&mut self, frame: &mut Frame, rect: Rect) {
        let [top, bottom] = split_vertical(
            rect,
            Values::Mins([
                rect.height.saturating_sub(STATS_BLOCK_HEIGHT),
                STATS_BLOCK_HEIGHT,
            ]),
        );

        let activity = self.activity.enabled;
        let count = self.active_list().total_items;
        let unit = match (activity, count) {
            (true, 1) => "event",
            (true, _) => "events",
            (false, 1) => "packet",
            (false, _) => "packets",
        };
        let mut title = if let Some(filter) = &self.filter {
            let details = if top.width > 47 {
                format!(" · {} · {count} {unit} ", filter.label)
            } else {
                format!(" · {count} {unit} ")
            };
            Line::from(vec![
                Span::styled(format!(" FILTER  0x{:08X} ", filter.id), match_style()),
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

        if activity && !self.activity.exclusions.is_empty() {
            let count = self.activity.exclusions.len();
            let label = if title.width() + 26 < top.width.into() {
                format!(" {count} excluded · O then E ")
            } else {
                format!(" −{count} ")
            };
            title.spans.push(Span::styled(label, excluded_style(true)));
        }

        let instructions = Line::from(vec![
            Span::styled(
                "To navigate use ",
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "<ArrowDown/Up>",
                Style::new()
                    .fg(KEY_BTN_FG)
                    .bg(KEY_BTN_BG)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" and ", Style::new().add_modifier(Modifier::BOLD)),
            Span::styled(
                "<Home/End>",
                Style::new()
                    .fg(KEY_BTN_FG)
                    .bg(KEY_BTN_BG)
                    .add_modifier(Modifier::BOLD),
            ),
        ]);

        let instructions = if self.can_toggle() {
            let mut keys = vec![
                Span::raw(" A ").fg(KEY_BTN_FG).bg(KEY_BTN_BG).bold(),
                Span::raw(if activity { " Packets " } else { " Activity " }).bold(),
            ];
            if self.filter.is_some() {
                keys.push(Span::styled(" Esc ", match_style()));
                keys.push(
                    Span::raw(" Clear filter ")
                        .fg(MATCH_BG)
                        .bg(RECORD_BG)
                        .bold(),
                );
            }
            if self.filter.is_none() || top.width >= 42 {
                keys.push(Span::raw(" ↑↓ Browse ").fg(MUTED));
            }
            if top.width >= 55 {
                keys.push(Span::raw(" Home/End ").fg(MUTED));
            }
            Line::from(keys)
        } else if self.filter.is_some() {
            Line::from(vec![
                Span::styled(" Esc ", match_style()),
                Span::raw(" Clear filter ")
                    .fg(MATCH_BG)
                    .bg(RECORD_BG)
                    .bold(),
                Span::raw("  ↑↓ Browse ").bold(),
            ])
        } else {
            instructions
        };
        let block = Block::bordered()
            .title(title)
            .title_bottom(instructions.centered())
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
        if count == 0 && (self.filter.is_some() || activity) {
            let text = if activity && !self.activity.exclusions.is_empty() {
                Span::raw("No visible events · O then E to review exclusions").fg(EXCLUDED_FG)
            } else if self.filter.is_some() {
                Span::raw(format!("No matching {unit} yet")).fg(MUTED)
            } else {
                Span::raw("Waiting for events…").fg(MUTED)
            };
            frame.render_widget(Paragraph::new(text), area);
        } else {
            self.active_list().render(frame, area);
        }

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

        let paragraph = Paragraph::new(Line::from(vec![
            Span::styled(format!("[DONE]:{done} "), Style::new().fg(Color::Green)),
            Span::styled(format!("[FAIL]:{fail} "), Style::new().fg(Color::Red)),
            Span::styled(format!("[INFO]:{debg} "), Style::new().fg(Color::Gray)),
            Span::styled(format!("[RECV]:{recv} "), Style::new().fg(Color::Magenta)),
            Span::styled(format!("[SENT]:{sent}"), Style::new().fg(Color::LightBlue)),
        ]))
        .left_aligned()
        .block(block);

        frame.render_widget(paragraph, bottom);
    }
}

impl Focusable for LogViewer {}

impl WithEventSystem for LogViewer {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<OutputEvent> for LogViewer {
    async fn callback(&mut self, event: OutputEvent) -> anyhow::Result<Vec<Echo>> {
        let mut moved = false;
        let start = self.activity.links.len();
        let target = self.filter_target();
        for item in event.items {
            let time = Local::now().format("%H:%M:%S").to_string();
            if let OutputItem::Packet(packet) = &item {
                let changed = self.activity.push(
                    &event.label,
                    packet,
                    self.list.stored_items(),
                    &time,
                    target,
                    &mut self.events,
                );
                moved |= self.activity.enabled && changed;
            }
            let matches = self
                .filter
                .as_ref()
                .is_none_or(|filter| filter.matches(&event.label, &item));
            let (kind, text) = match item {
                OutputItem::Message(message) => (ItemType::Message(message.msg_type), message.text),
                OutputItem::Packet(packet) => (
                    ItemType::Packet(packet.metadata.packet_type),
                    packet.metadata.packet_name,
                ),
            };
            let changed = self.list.add_item(
                kind,
                Self::make_item(kind, text, format!("[{time}]")),
                matches,
            );
            moved |= !self.activity.enabled && changed;
        }
        // Notify once per batch, even when a snapshot describes many events.
        let end = self.activity.links.len();
        if start < end {
            self.emit_up(events::ActivityAdded(start..end)).await?;
        }
        // The selection channel is bounded and drained only after this callback.
        if moved {
            return self.callback(list::events::SelectionChanged).await;
        }

        Ok(vec![])
    }
}

impl EventHandler<KeyEvent> for LogViewer {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        if event.code == KeyCode::Right
            || (self.in_activity() && matches!(event.code, KeyCode::PageUp | KeyCode::PageDown))
        {
            self.active_list().autoscroll(false);
        } else {
            self.active_list().emit_down(event).await?;
        }

        Ok(vec![])
    }
}

impl EventHandler<list::events::SelectionChanged> for LogViewer {
    async fn callback(&mut self, _: list::events::SelectionChanged) -> anyhow::Result<Vec<Echo>> {
        // get actual list state and emit root event
        if let Some(index) = self.selected() {
            self.emit_up(events::SelectedIndex(index)).await?;
        }

        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for LogViewer {
        local_events = [list::events::SelectionChanged, KeyEvent];
        parent_events = [KeyEvent, OutputEvent];
        children = [list, events];
    }
}
