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
use crate::client::{Activity, MsgType, PacketType, ServerLabel};
use crate::plugins::tui::components::app::OutputItem;
use crate::plugins::tui::components::list::ItemType;
use crate::plugins::tui::components::objects::{Exclusions, Objects};
use crate::plugins::tui::layout::{Values, split_vertical};
use crate::plugins::tui::theme::{
    EXCLUDED_FG, HEADER_BG, KEY_BTN_BG, KEY_BTN_FG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, RECORD_BG,
    TITLE_BG, TITLE_FG, excluded_style, match_style,
};
use crate::plugins::tui::theme::{LIST_HIGHLIGHT_BG, LIST_HIGHLIGHT_FG};
use crate::plugins::tui::traits::{Focusable, UIComponent};
use history::{History, Row, time};

const STATS_BLOCK_HEIGHT: u16 = 3;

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

    pub fn details(&mut self, index: usize) -> Option<(ServerLabel, OutputItem, Option<Activity>)> {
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

    pub fn filter(&mut self, target: Option<(ServerLabel, u64)>) -> Option<usize> {
        let mut query = self.history.query.clone();
        query.target = target;
        self.history.filter(query, &self.activity, false);
        self.selected()
    }

    pub fn navigate(&mut self, code: KeyCode) -> bool {
        self.history.navigate(self.activity.enabled as usize, code)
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
    ) -> bool {
        let mut ids = Vec::new();
        let mut events = Vec::new();
        if let OutputItem::Packet(packet) = &item {
            if let Some(source) = objects.source(label)
                && let Ok(json) = serde_json::from_str(&packet.content.json)
            {
                ids = source.references(&json);
            }
            events = self.activity.push(label, packet);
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
        };
        self.history.push(row, self.activity.enabled as usize).await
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
        let count = self.history.count(activity as usize);
        let unit = match (activity, count) {
            (true, 1) => "event",
            (true, _) => "events",
            (false, 1) => "packet",
            (false, _) => "packets",
        };
        let mut title = if let Some((label, id)) = self.filter_target() {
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
            if self.filter_target().is_some() {
                keys.push(Span::styled(" Esc ", match_style()));
                keys.push(
                    Span::raw(" Clear filter ")
                        .fg(MATCH_BG)
                        .bg(RECORD_BG)
                        .bold(),
                );
            }
            if self.filter_target().is_none() || top.width >= 42 {
                keys.push(Span::raw(" ↑↓ Browse ").fg(MUTED));
            }
            if top.width >= 55 {
                keys.push(Span::raw(" Home/End ").fg(MUTED));
            }
            Line::from(keys)
        } else if self.filter_target().is_some() {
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
        if count == 0 && (self.filter_target().is_some() || activity) {
            let text = if activity && !self.history.query.exclusions.is_empty() {
                Span::raw("No visible events · O then E to review exclusions").fg(EXCLUDED_FG)
            } else if self.filter_target().is_some() {
                Span::raw(format!("No matching {unit} yet")).fg(MUTED)
            } else {
                Span::raw("Waiting for events…").fg(MUTED)
            };
            frame.render_widget(Paragraph::new(text), area);
        } else {
            let (items, selected) =
                self.history
                    .window(activity as usize, area.height as usize, &self.activity);
            let list = List::new(items).highlight_style(
                Style::new()
                    .fg(LIST_HIGHLIGHT_FG)
                    .bg(LIST_HIGHLIGHT_BG)
                    .bold(),
            );
            frame.render_stateful_widget(
                list,
                area,
                &mut ListState::default().with_selected(selected),
            );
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
