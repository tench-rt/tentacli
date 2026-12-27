use async_event_emitter::AsyncEventEmitter;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{List, ListItem, ListState};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub mod events;

use crate::client::prelude::*;
use crate::events_runtime;
use crate::plugins::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::tui::theme::{LIST_HIGHLIGHT_BG, LIST_HIGHLIGHT_FG};
use crate::plugins::tui::traits::{Paginator, UIComponent};

#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub enum ItemType {
    Message(MsgType),
    Packet(PacketType),
}

#[derive(Default)]
pub struct StyledList {
    pub counter: HashMap<ItemType, usize>,
    pub total_items: usize,
    pub marked: HashSet<usize>,
    items: Vec<(ItemType, ListItem<'static>)>,
    visible: Option<Vec<usize>>,
    state: ListState,
    markable: bool,
    scroll_mode: ScrollMode,
    event_system: EventSystem,
}

impl StyledList {
    pub fn stored_items(&self) -> usize {
        self.items.len()
    }

    pub fn replace_item(&mut self, index: usize, item: ListItem<'static>) {
        self.items[index].1 = item;
    }

    #[allow(dead_code)]
    pub fn set_markable(mut self) -> Self {
        self.markable = true;
        self
    }

    #[allow(dead_code)]
    pub fn markable(&self) -> bool {
        self.markable
    }

    pub fn selected(&self) -> Option<Vec<usize>> {
        let mut selected = vec![];

        if self.markable {
            selected.extend(self.marked.iter().copied());
        } else if let Some(index) = self.state.selected().filter(|&i| i < self.total_items) {
            selected.push(self.original_index(index));
        }

        if selected.is_empty() {
            None
        } else {
            Some(selected)
        }
    }

    fn original_index(&self, index: usize) -> usize {
        self.visible
            .as_ref()
            .map_or(index, |indices| indices[index])
    }

    pub fn filter(&mut self, visible: Option<Vec<usize>>) {
        let current = self.selected().and_then(|v| v.first().copied());
        self.total_items = visible.as_ref().map_or(self.items.len(), Vec::len);
        let index = current
            .and_then(|index| match &visible {
                Some(indices) => indices.binary_search(&index).ok(),
                None => Some(index),
            })
            .or_else(|| self.total_items.checked_sub(1));
        self.visible = visible;
        self.state = ListState::default().with_selected(index);
        self.autoscroll(false);
    }

    /// Return whether the selection moved so the parent can notify once per batch.
    pub fn add_item(
        &mut self,
        item_type: ItemType,
        item: ListItem<'static>,
        matches: bool,
    ) -> bool {
        self.items.push((item_type, item));
        *self.counter.entry(item_type).or_insert(0) += 1;
        if let Some(indices) = self.visible.as_mut() {
            if !matches {
                return false;
            }
            indices.push(self.items.len() - 1);
        }
        self.total_items += 1;

        if self.scroll_mode == ScrollMode::Auto || self.total_items == 1 {
            self.last();
            return true;
        }

        false
    }

    pub fn set_items(&mut self, item_type: ItemType, items: Vec<ListItem<'static>>) {
        self.visible = None;
        self.state = ListState::default();
        self.marked.clear();
        self.items = items.into_iter().map(|item| (item_type, item)).collect();
        self.total_items = self.items.len();
    }

    pub fn mark_item(&mut self) {
        if let Some(index) = self.state.selected() {
            self.toggle(index);
        }
    }

    fn toggle(&mut self, index: usize) {
        if self.marked.take(&index).is_none() {
            self.marked.insert(index);
        }
    }

    #[allow(dead_code)]
    pub fn contains(&mut self, index: usize) -> bool {
        self.marked.contains(&index)
    }

    pub fn is_autoscrolling(&self) -> bool {
        self.scroll_mode == ScrollMode::Auto
    }

    pub fn autoscroll(&mut self, enabled: bool) {
        self.scroll_mode = if enabled {
            ScrollMode::Auto
        } else {
            ScrollMode::Manual
        };
    }
}

impl UIComponent for StyledList {
    fn render(&mut self, frame: &mut Frame, rect: Rect) {
        // Log rows are one line high. Only clone the visible window each frame.
        let height = rect.height as usize;
        let mut start = self
            .state
            .offset()
            .min(self.total_items.saturating_sub(height));
        if let Some(index) = self.state.selected() {
            start = start.min(index).max((index + 1).saturating_sub(height));
        }
        *self.state.offset_mut() = start;
        let items = (start..(start + height).min(self.total_items))
            .map(|index| self.items[self.original_index(index)].1.clone());

        let list = List::new(items).highlight_style(
            Style::new()
                .fg(LIST_HIGHLIGHT_FG)
                .bg(LIST_HIGHLIGHT_BG)
                .add_modifier(Modifier::BOLD),
        );

        let mut window = ListState::default().with_selected(
            self.state
                .selected()
                .and_then(|index| index.checked_sub(start)),
        );
        frame.render_stateful_widget(list, rect, &mut window);
    }
}

impl WithEventSystem for StyledList {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<KeyEvent> for StyledList {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        if self.total_items == 0 {
            return Ok(vec![]);
        }
        match event.code {
            KeyCode::Down => {
                self.autoscroll(false);
                self.next();
                self.emit_up(events::SelectionChanged).await?;
            }
            KeyCode::Up => {
                self.autoscroll(false);
                self.prev();
                self.emit_up(events::SelectionChanged).await?;
            }
            KeyCode::Home => {
                self.autoscroll(false);
                self.first();
                self.emit_up(events::SelectionChanged).await?;
            }
            KeyCode::End => {
                self.autoscroll(true);
                self.last();
                self.emit_up(events::SelectionChanged).await?;
            }
            KeyCode::Esc => {
                self.autoscroll(true);
            }
            KeyCode::Char(' ') if self.markable() => self.mark_item(),
            _ => {}
        }

        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for StyledList {
        local_events = [KeyEvent];
    }
}

impl Paginator for StyledList {
    fn prev(&mut self) {
        let first_index = 0;

        match self.state.selected() {
            Some(index) if index == first_index => self.last(),
            Some(index) => self.state.select(Some(index - 1)),
            None => self.last(),
        }
    }

    fn next(&mut self) {
        match self.state.selected() {
            Some(index) if index == self.total_items.saturating_sub(1) => self.state.select_first(),
            Some(index) => self.state.select(Some(index + 1)),
            None => self.state.select_first(),
        }
    }

    fn first(&mut self) {
        self.state.select_first();
    }

    fn last(&mut self) {
        self.state.select(self.total_items.checked_sub(1));
    }
}

#[derive(Default, PartialEq)]
enum ScrollMode {
    Auto,
    #[default]
    Manual,
}
