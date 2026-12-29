use async_event_emitter::AsyncEventEmitter;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod exclusions;
mod observer;
mod render;
mod shortcuts;
mod table;
#[cfg(test)]
mod tests;
mod timeline;

use crate::client::prelude::*;
use crate::client::{PluginLoader, SharedContext};
use crate::events_runtime;
use crate::plugins::ui::tui::components::app::events::ClearFilter;
use crate::plugins::ui::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::ui::tui::traits::Focusable;
pub use exclusions::Exclusions;
use observer::Pin;
use table::ObserverRows;

type Key = (ServerLabel, u64);

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Pane {
    #[default]
    Auto,
    State,
    History,
}

struct Row {
    label: ServerLabel,
    object: ObjectRow,
}

impl Row {
    fn key(&self) -> Key {
        (self.label, self.object.id)
    }

    fn matches(&self, query: &str) -> bool {
        if let Some(hex) = query.strip_prefix("0x") {
            return format!("{:08x}", self.object.id).starts_with(hex)
                || format!("{:x}", self.object.id).starts_with(hex)
                || u64::from_str_radix(hex, 16) == Ok(self.object.id);
        }
        query.is_empty()
            || self.object.name.to_lowercase().contains(query)
            || self.object.id.to_string().contains(query)
            || (query.bytes().any(|b| b.is_ascii_alphabetic())
                && format!("{:08x}", self.object.id).contains(query))
    }
}

#[derive(Default)]
pub struct Objects {
    event_system: EventSystem,
    context: SharedContext,
    sources: BTreeMap<ServerLabel, ObjectSource>,
    activity_sources: BTreeSet<ServerLabel>,
    opened: bool,
    pub(super) fullscreen: bool,
    observing: bool,
    dirty: bool,
    refreshed: Option<Instant>,
    rows: Vec<Row>,
    timeline: Option<timeline::Timeline>,
    kinds: Vec<(&'static str, usize)>,
    kind: Option<&'static str>,
    selected: usize,
    search: String,
    searching: bool,
    pins: Vec<Pin>,
    paused: Vec<Pin>,
    exclusions: Arc<Exclusions>,
    show_excluded: bool,
    excluded_index: usize,
    current: usize,
    filter: Option<Key>,
    focus_id: Option<Key>,
    field_scroll: usize,
    pane: Pane,
    fields_area: Rect,
    history_area: Rect,
    field_rows: ObserverRows,
    history_rows: ObserverRows,
    page: usize,
}

impl Objects {
    pub fn new(context: SharedContext) -> Self {
        let mut activity_sources = BTreeSet::new();
        let sources = inventory::iter::<PluginLoader<dyn ProcessorPlugin>>
            .into_iter()
            .filter_map(|loader| {
                let plugin = (loader.load)();
                if plugin.activity_source().is_some() {
                    activity_sources.insert(plugin.label());
                }
                Some((plugin.label(), plugin.object_source()?))
            })
            .collect();
        Self {
            context,
            sources,
            activity_sources,
            ..Self::default()
        }
    }

    pub fn invalidate(&mut self) {
        if self.timeline.is_none() {
            self.dirty = true;
        }
    }

    pub fn record(&mut self, label: ServerLabel, time: &str, event: &Activity) {
        for pin in &mut self.pins {
            if pin.key.0 == label && event.objects.contains(&pin.key.1) {
                pin.live().record(time, event, &self.exclusions);
            }
        }
    }

    pub fn refilter_events(&mut self) {
        for pin in &mut self.pins {
            pin.refilter(&self.exclusions);
            if self.timeline.is_some() {
                pin.live().refilter(&self.exclusions);
            }
        }
    }

    pub fn searching(&self) -> bool {
        self.opened && self.searching
    }

    pub fn source(&self, label: ServerLabel) -> Option<ObjectSource> {
        self.sources.get(label).copied()
    }

    pub fn selected(&self) -> Option<(ServerLabel, u64, ObjectSource)> {
        if self.show_excluded {
            return None;
        }
        let (label, id) = if self.observing {
            self.pins.get(self.current)?.key
        } else {
            self.rows.get(self.selected)?.key()
        };
        Some((label, id, self.source(label)?))
    }

    pub fn close(&mut self) {
        self.opened = false;
        self.fullscreen = false;
        self.show_excluded = false;
        self.searching = false;
    }

    pub fn tick(&mut self) {
        for pin in &mut self.pins {
            pin.live().drain();
        }
        if self.opened && !self.observing && !self.show_excluded {
            self.refresh_if_due();
        }
    }

    fn refresh_if_due(&mut self) {
        // A busy world can send many updates per frame. Only rebuild summaries
        // when the table is on screen, at most ten times per second.
        if self
            .refreshed
            .is_none_or(|t| self.dirty && t.elapsed() >= Duration::from_millis(100))
        {
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        if let Some(rows) = self.historical_rows() {
            self.update_rows(rows);
            return;
        }
        self.dirty = true;
        let Ok(ctx) = self.context.try_read() else {
            return;
        };
        let rows = self.list_rows(&ctx);
        drop(ctx);
        self.update_rows(rows);
    }

    fn list_rows(&self, ctx: &CtxMap) -> Vec<Row> {
        let mut rows = Vec::new();
        for (&label, source) in &self.sources {
            rows.extend(
                (source.list)(ctx)
                    .into_iter()
                    .map(|object| Row { label, object }),
            );
        }
        rows
    }

    fn update_rows(&mut self, mut rows: Vec<Row>) {
        let selected = self
            .focus_id
            .take()
            .or_else(|| self.rows.get(self.selected).map(Row::key));
        let mut counts = BTreeMap::new();
        let query = self.search.to_lowercase();
        rows.retain(|row| {
            !self.exclusions.hides(row.key(), row.object.kind) && row.matches(&query)
        });
        for row in &rows {
            *counts.entry(row.object.kind).or_default() += 1;
        }
        if self.kind.is_some_and(|kind| !counts.contains_key(kind)) {
            self.kind = None;
        }
        self.kinds = counts.into_iter().collect();
        if let Some(kind) = self.kind {
            rows.retain(|row| row.object.kind == kind);
        }
        rows.sort_unstable_by_key(Row::key);
        self.selected = selected
            .and_then(|key| rows.binary_search_by_key(&key, Row::key).ok())
            .unwrap_or_else(|| self.selected.min(rows.len().saturating_sub(1)));
        self.rows = rows;
        self.dirty = false;
        self.refreshed = Some(Instant::now());
    }

    fn switch(&mut self, forward: bool) {
        if self.observing {
            self.current = cycle(self.current, self.pins.len(), forward);
            self.reset_scroll();
        } else {
            let index = self
                .kinds
                .iter()
                .position(|(kind, _)| Some(*kind) == self.kind)
                .map_or(0, |i| i + 1);
            let next = cycle(index, self.kinds.len() + 1, forward);
            self.kind = next.checked_sub(1).map(|i| self.kinds[i].0);
            self.selected = 0;
            self.refresh();
        }
    }

    fn reset_scroll(&mut self) {
        self.field_scroll = 0;
        self.field_rows = ObserverRows::default();
        self.history_rows = ObserverRows::default();
        self.pane = Pane::Auto;
    }

    pub fn mouse(&mut self, event: MouseEvent) {
        let code = match event.kind {
            MouseEventKind::ScrollUp => Some(KeyCode::Up),
            MouseEventKind::ScrollDown => Some(KeyCode::Down),
            MouseEventKind::Down(MouseButton::Left) if self.observing => None,
            _ => return,
        };
        let point = Position::new(event.column, event.row);
        let fields = self.fields_area.contains(point);
        if !fields && !self.history_area.contains(point) {
            return;
        }
        if self.observing && !self.show_excluded {
            self.pane = if fields { Pane::State } else { Pane::History };
        }
        if let Some(code) = code {
            self.scroll(code, 3);
        } else if self.observing
            && !self.show_excluded
            && let Some(pin) = self.pins.get_mut(self.current)
        {
            let (area, index, rows) = if fields {
                (self.fields_area, &mut self.field_scroll, &self.field_rows)
            } else {
                (
                    self.history_area,
                    &mut pin.history_scroll,
                    &self.history_rows,
                )
            };
            if let Some(line) = event.row.checked_sub(area.y + 2)
                && let Some(row) = rows.at_line(usize::from(line))
            {
                *index = row;
            }
        }
    }

    fn scroll(&mut self, code: KeyCode, step: usize) {
        let mut step = if matches!(code, KeyCode::PageUp | KeyCode::PageDown) {
            self.page.max(1)
        } else {
            step
        };
        let (index, last) = if self.show_excluded {
            (
                &mut self.excluded_index,
                self.exclusions.len().saturating_sub(1),
            )
        } else if self.observing {
            let Some(pin) = self.pins.get_mut(self.current) else {
                return;
            };
            if self.pane == Pane::State {
                step = self.field_rows.step(self.field_scroll, step, code);
                (&mut self.field_scroll, pin.fields.len().saturating_sub(1))
            } else {
                step = self.history_rows.step(pin.history_scroll, step, code);
                let last = pin.rows().count().saturating_sub(1);
                (&mut pin.history_scroll, last)
            }
        } else {
            (&mut self.selected, self.rows.len().saturating_sub(1))
        };
        *index = match code {
            KeyCode::Down | KeyCode::PageDown => (*index + step).min(last),
            KeyCode::Up | KeyCode::PageUp => index.saturating_sub(step),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => *index,
        };
    }

    pub async fn follow_filter(&mut self, target: Option<Key>) {
        if self.filter == target {
            return;
        }
        if let Some(index) = self.pins.iter().position(|pin| pin.temporary) {
            self.remove_pin(index).await;
        }
        self.filter = target;
        self.focus_id = target;
        if let Some(key) = target {
            self.pin(key, true).await;
        }
    }

    async fn pin(&mut self, key: Key, temporary: bool) {
        if self.paused.iter().any(|pin| pin.key == key) {
            return;
        }
        if let Some(index) = self.pins.iter().position(|pin| pin.key == key) {
            self.current = index;
        } else {
            // Take the initial state and subscribe under the same lock.
            let mut ctx = self.context.write().await;
            let state = (self.sources[&key.0].inspect)(&ctx, key.1);
            if !temporary && state.is_none() && self.timeline.is_none() {
                self.dirty = true;
                return;
            }
            // A packet may refer to an object that is already out of view.
            let (kind, name) = self
                .rows
                .iter()
                .find(|row| row.key() == key)
                .map(|row| (row.object.kind, row.object.name.clone()))
                .unwrap_or(("Object", String::new()));
            let mut pin = Pin::new(
                key,
                kind,
                name,
                state,
                temporary,
                self.activity_sources.contains(key.0),
            );
            if let Some(timeline) = &mut self.timeline {
                timeline.pins.remove(&key);
                pin.historical(
                    timeline.range,
                    timeline.rows.get(&key),
                    Default::default(),
                    &self.exclusions,
                );
            }
            if self.exclusions.hides(key, &pin.kind) {
                return;
            }
            self.current = self.pins.len();
            self.pins.push(pin);
            self.watch_pins(&mut ctx);
        }
        self.reset_scroll();
    }

    async fn toggle_pin(&mut self) -> anyhow::Result<()> {
        let Some((label, id, _)) = self.selected() else {
            return Ok(());
        };
        let key = (label, id);
        if let Some(index) = self.pins.iter().position(|pin| pin.key == key) {
            self.remove_pin(index).await;
            if self.filter == Some(key) {
                self.emit_up(ClearFilter).await?;
            }
        } else {
            self.pin(key, false).await;
        }
        Ok(())
    }

    async fn remove_pin(&mut self, index: usize) {
        self.pins.remove(index);
        if self.current > index {
            self.current -= 1;
        }
        self.current = self.current.min(self.pins.len().saturating_sub(1));
        self.reset_scroll();
        let mut ctx = self.context.write().await;
        self.watch_pins(&mut ctx);
    }

    fn watch_pins(&self, ctx: &mut CtxMap) {
        if self.pins.is_empty() {
            ctx.remove::<ContextObserver>();
            return;
        }
        let captures: Vec<_> = self
            .pins
            .iter()
            .map(|pin| pin.capture(self.sources[&pin.key.0]))
            .collect();
        let observe: ContextObserver = Box::new(move |label, ctx| {
            for capture in &captures {
                capture(label, ctx);
            }
        });
        ctx.insert(observe);
    }

    fn search_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.searching = false;
                self.search.clear();
            }
            KeyCode::Tab => {
                self.searching = false;
                return;
            }
            KeyCode::Backspace => {
                if self.search.pop().is_none() {
                    return;
                }
            }
            KeyCode::Char(ch) if self.search.len() < 128 => self.search.push(ch),
            _ => return self.scroll(code, 1),
        }
        // A new query starts at the first match. Never open a previous result
        // if refresh has to wait for a live update to release the context.
        self.rows.clear();
        self.focus_id = None;
        self.selected = 0;
        self.refresh();
    }
}

fn cycle(index: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if forward {
        (index + 1) % count
    } else {
        (index + count - 1) % count
    }
}

impl Focusable for Objects {
    fn holds_focus(&mut self) -> bool {
        self.opened
    }

    fn on_focus(&mut self) {
        self.opened = true;
        self.refresh();
    }
}

impl WithEventSystem for Objects {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<KeyEvent> for Objects {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        if self.searching {
            if event.code != KeyCode::Enter {
                self.search_key(event.code);
                return Ok(vec![]);
            }
            // Typing never waits for a writer, but Enter needs the latest query's results.
            if self.rows.is_empty() && self.dirty && self.timeline.is_none() {
                let rows = self.list_rows(&*self.context.read().await);
                self.update_rows(rows);
            }
        }
        if self.show_excluded {
            self.excluded_key(event.code).await?;
            return Ok(vec![]);
        }
        match event.code {
            KeyCode::Esc
                if self.observing
                    && self
                        .pins
                        .get(self.current)
                        .is_some_and(|p| p.field_filter.is_some()) =>
            {
                self.pins[self.current].filter_field(None);
                self.history_rows.crop = 0;
            }
            KeyCode::Esc | KeyCode::Char('o' | 'O') => self.close(),
            KeyCode::F(3) => self.fullscreen = !self.fullscreen,
            KeyCode::Tab | KeyCode::BackTab => {
                self.observing = !self.observing;
                if !self.observing {
                    self.refresh();
                }
            }
            KeyCode::Left | KeyCode::Right => self.switch(event.code == KeyCode::Right),
            KeyCode::Char(' ' | 'p' | 'P') => self.toggle_pin().await?,
            KeyCode::Char('x' | 'X') => {
                self.exclude(
                    event.code == KeyCode::Char('X')
                        || event.modifiers.contains(KeyModifiers::SHIFT),
                )
                .await?;
            }
            KeyCode::Char('e' | 'E') => self.show_excluded = true,
            KeyCode::Char('/') if self.observing => {
                let field = (self.pane == Pane::State).then_some(self.field_scroll);
                if self
                    .pins
                    .get_mut(self.current)
                    .is_some_and(|pin| pin.filter_field(field))
                {
                    self.history_rows.crop = 0;
                    self.pane = Pane::History;
                }
            }
            KeyCode::Char('g' | 'G') if self.observing && self.pane != Pane::State => {
                if let Some(pin) = self.pins.get_mut(self.current) {
                    pin.toggle_group();
                    self.history_rows.crop = 0;
                }
            }
            KeyCode::Char('h' | 'H') if self.observing => {
                if self
                    .pins
                    .get_mut(self.current)
                    .is_some_and(Pin::toggle_history)
                {
                    self.history_rows.crop = 0;
                    self.pane = Pane::History;
                }
            }
            KeyCode::Enter if self.observing => {
                self.pane = if self.pane == Pane::State {
                    Pane::History
                } else {
                    Pane::State
                };
            }
            KeyCode::Enter => {
                if let Some(key) = self.rows.get(self.selected).map(Row::key) {
                    self.pin(key, false).await;
                    self.observing = self
                        .pins
                        .get(self.current)
                        .is_some_and(|pin| pin.key == key);
                    if self.observing {
                        self.searching = false;
                    }
                }
            }
            KeyCode::Char('/') if !self.observing => {
                self.searching = true;
                self.selected = 0;
            }
            KeyCode::Char('c' | 'C') => {
                if !self.observing {
                    self.search.clear();
                    self.kind = None;
                    self.refresh();
                }
                if self.filter.is_some() {
                    self.emit_up(ClearFilter).await?;
                }
            }
            code => self.scroll(code, 1),
        }
        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for Objects {
        local_events = [KeyEvent];
    }
}
