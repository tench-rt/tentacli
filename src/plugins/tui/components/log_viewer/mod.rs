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

pub mod events;

use crate::client::{Echo, MsgType, ObjectSource, PacketType, ServerLabel};
use crate::events_runtime;
use crate::plugins::tui::components::app::OutputItem;
use crate::plugins::tui::components::app::events::OutputEvent;
use crate::plugins::tui::components::list::{self, ItemType, StyledList};
use crate::plugins::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::tui::layout::{Values, split_vertical};
use crate::plugins::tui::theme::{
    KEY_BTN_BG, KEY_BTN_FG, MATCH_BG, RECORD_BG, TITLE_BG, TITLE_FG, match_style,
};
use crate::plugins::tui::traits::{Focusable, UIComponent};

const STATS_BLOCK_HEIGHT: u16 = 3;

pub struct LogViewer {
    list: StyledList,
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

        Self {
            list,
            event_system: EventSystem::default(),
            filter: None,
        }
    }
}

impl LogViewer {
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
        self.list.selected().map(|indices| indices[0])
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

    fn make_item(item_type: ItemType, text: String) -> ListItem<'static> {
        let text = match item_type {
            ItemType::Message(MsgType::Success) => format!("[DONE]: {text}"),
            ItemType::Message(MsgType::Error) => format!("[FAIL]: {text}"),
            ItemType::Message(MsgType::Info) => format!("[INFO]: {text}"),
            ItemType::Packet(PacketType::Incoming) => format!("[RECV]: {text}"),
            ItemType::Packet(PacketType::Outgoing) => format!("[SEND]: {text}"),
        };

        let local_time = Local::now().format("[%H:%M:%S]").to_string();
        ListItem::new(Line::from(vec![
            Span::styled(
                local_time.to_string(),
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

        let title = if let Some(filter) = &self.filter {
            let details = if top.width > 47 {
                format!(" · {} · {} packets ", filter.label, self.list.total_items)
            } else {
                format!(" · {} ", self.list.total_items)
            };
            Line::from(vec![
                Span::styled(format!(" FILTER  0x{:08X} ", filter.id), match_style()),
                Span::raw(details).fg(MATCH_BG).bg(RECORD_BG).bold(),
            ])
            .left_aligned()
        } else {
            Line::from(Span::raw("LOG OUTPUT").fg(TITLE_FG).bg(TITLE_BG).bold()).right_aligned()
        };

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

        let instructions = if self.filter.is_some() {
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

        let area = top.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        if self.filter.is_some() && self.list.total_items == 0 {
            frame.render_widget(Paragraph::new("No matching packets yet").dark_gray(), area);
        } else {
            self.list.render(frame, area);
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
        for item in event.items {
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
            moved |= self
                .list
                .add_item(kind, Self::make_item(kind, text), matches);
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
        if event.code == KeyCode::Right {
            self.list.autoscroll(false);
        } else {
            self.list.emit_down(event).await?;
        }

        Ok(vec![])
    }
}

impl EventHandler<list::events::SelectionChanged> for LogViewer {
    async fn callback(&mut self, _: list::events::SelectionChanged) -> anyhow::Result<Vec<Echo>> {
        // get actual list state and emit root event
        if let Some(indices) = self.list.selected() {
            self.emit_up(events::SelectedIndex(indices[0])).await?;
        }

        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for LogViewer {
        local_events = [list::events::SelectionChanged, KeyEvent];
        parent_events = [KeyEvent, OutputEvent];
        children = [list];
    }
}
