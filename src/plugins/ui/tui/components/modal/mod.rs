use async_event_emitter::AsyncEventEmitter;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::prelude::Color::LightYellow;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, ListItem};
use std::sync::Arc;

pub mod events;

use crate::client::prelude::*;
use crate::events_runtime;
use crate::plugins::ui::tui::components::app::events::ChoicesEvent;
use crate::plugins::ui::tui::components::list::{ItemType, StyledList};
use crate::plugins::ui::tui::components::shortcuts::{Shortcut, hints, shortcut};
use crate::plugins::ui::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::ui::tui::layout::center;
use crate::plugins::ui::tui::settings::Settings;
use crate::plugins::ui::tui::traits::{Focusable, UIComponent};

#[derive(Default)]
pub struct Modal {
    list: StyledList,
    title: String,
    opened: bool,
    event_system: EventSystem,
}

impl Modal {
    pub fn shortcuts(&self) -> Vec<Shortcut> {
        let mut keys = vec![
            shortcut("↑↓", "Select"),
            shortcut("Enter", "Confirm").hint_if(self.list.selected().is_some()),
        ];
        if self.list.markable() {
            keys.push(shortcut("Space", "Mark"));
        }
        keys.push(shortcut("Home/End", "First/last"));
        keys
    }

    pub fn set_items(&mut self, items: ChoiceItems) {
        self.list.set_items(
            ItemType::Message(MsgType::default()),
            items
                .iter()
                .map(|item| {
                    ListItem::new(Line::from(vec![Span::styled(
                        item.to_string(),
                        Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD),
                    )]))
                })
                .collect(),
        );
    }

    pub fn open(&mut self) {
        self.opened = true;
    }

    pub fn close(&mut self) {
        self.opened = false;
    }

    pub fn opened(&self) -> bool {
        self.opened
    }
}

impl UIComponent for Modal {
    fn render(&mut self, frame: &mut Frame, rect: Rect, settings: &Settings) {
        if self.opened() {
            let instructions = hints(self.shortcuts(), rect.width.saturating_sub(2));
            let title = Line::from(
                Span::raw(&self.title)
                    .fg(Color::LightRed)
                    .bg(LightYellow)
                    .add_modifier(Modifier::BOLD),
            );

            let block = Block::bordered()
                .title(title.centered())
                .title_bottom(instructions)
                .border_set(border::ROUNDED);

            frame.render_widget(Clear, rect);
            frame.render_widget(block, rect);

            self.list.render(
                frame,
                center(rect, Constraint::Percentage(50), Constraint::Percentage(50)),
                settings,
            );
        }
    }
}

impl Focusable for Modal {
    fn holds_focus(&mut self) -> bool {
        self.opened()
    }
}

impl WithEventSystem for Modal {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<KeyEvent> for Modal {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        let mut output = vec![];

        if event.code == KeyCode::Enter
            && let Some(selected) = self.list.selected()
        {
            output.push(Echo::Choose(selected));
            self.close();
            self.emit_up(events::Close).await?;
        }

        self.list.emit_down(event).await?;

        Ok(output)
    }
}

impl EventHandler<ChoicesEvent> for Modal {
    async fn callback(&mut self, event: ChoicesEvent) -> anyhow::Result<Vec<Echo>> {
        self.open();

        let ChoicesEvent(items) = event;
        self.set_items(items);

        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for Modal {
        local_events = [KeyEvent];
        parent_events = [KeyEvent, ChoicesEvent];
        children = [list];
    }
}
