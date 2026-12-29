use async_event_emitter::AsyncEventEmitter;
use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyCode, KeyEvent, KeyEventKind,
};
use futures::{FutureExt, StreamExt};
use ratatui::Frame;
use ratatui::layout::{Constraint, Margin, Rect};
use ratatui::prelude::{Color, Line, Modifier, Span};
use ratatui::style::{Style, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{Block, Clear};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

pub mod events;
mod save;
#[cfg(all(
    test,
    any(
        feature = "barony",
        feature = "mindustry",
        feature = "terraria",
        feature = "windward",
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa"
    )
))]
mod tests;
mod time;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::events_runtime;
use crate::plugins::ui::tui::components::app::events::{
    ChoicesEvent, ClearFilter, ExclusionsChanged,
};
use crate::plugins::ui::tui::components::help::{Group, Help};
use crate::plugins::ui::tui::components::json_navigator::{self, JsonNavigator};
use crate::plugins::ui::tui::components::log_viewer::LogViewer;
use crate::plugins::ui::tui::components::modal::Modal;
use crate::plugins::ui::tui::components::objects::Objects;
use crate::plugins::ui::tui::components::settings::{Dialog, Tab};
use crate::plugins::ui::tui::components::shortcuts::{
    F1_HELP, HELP, OBJECTS, QUIT, SAVE, SETTINGS,
};
use crate::plugins::ui::tui::events::traits::{
    EventHandler, EventSystem, EventsRuntime, WithEventSystem,
};
use crate::plugins::ui::tui::layout::{Values, center, split_horizontal};
use crate::plugins::ui::tui::settings::{Settings, SettingsFile};
use crate::plugins::ui::tui::theme::{APP_TITLE_FG, BLACK_BG, MUTED, panel_focus};
use crate::plugins::ui::tui::traits::{Focusable, UIComponent};

#[derive(Default)]
pub struct App {
    app_name: String,
    event_system: EventSystem,
    selected_label: Option<ServerLabel>,
    echo_senders: Arc<HashMap<ServerLabel, Sender<Echo>>>,
    shutdown: CancellationToken,

    // app components
    modal: Modal,
    save: save::Save,
    time: time::TimeDialog,
    help: Option<Help>,
    settings: SettingsFile,
    dialog: Option<Dialog>,
    missed: u64,
    objects: Objects,
    log_viewer: LogViewer,
    json_navigator: JsonNavigator,
}

impl App {
    pub fn new(app_name: &str) -> Self {
        Self {
            app_name: app_name.to_string(),
            ..Default::default()
        }
    }

    fn editing(&self) -> bool {
        !self.modal.opened()
            && (self.time.open
                || self.save.editing()
                || (!self.save.open && self.objects.searching()))
    }

    fn keyboard_help(&mut self) -> Help {
        let mut help = Help::default();
        let mut global = vec![HELP, SETTINGS, QUIT];
        let view = if self.log_viewer.in_activity() {
            Group::Activity
        } else {
            Group::Log
        };
        help.section(view, self.log_viewer.shortcuts(), false);
        help.section(
            Group::Json,
            self.json_navigator.shortcuts(),
            self.json_navigator.holds_focus(),
        );
        if self.objects.available() {
            global.push(OBJECTS);
            self.objects.add_help(&mut help);
        }
        help.section(Group::Time, self.time.shortcuts(), self.time.open);
        if self.save.recorder.is_some() {
            global.push(SAVE);
            help.section(Group::Save, self.save.shortcuts(), self.save.open);
        }
        if self.modal.opened() {
            help.section(Group::Choices, self.modal.shortcuts(), true);
        }
        help.section(Group::Global, global, false);
        help
    }

    fn preview_settings(&mut self, active: bool) {
        let mode = usize::from(self.log_viewer.in_activity());
        self.log_viewer.history.preview(mode, active);
        self.json_navigator.preview(active);
        self.dialog = active.then(|| Dialog::new(self.settings.saved, self.objects.available()));
    }

    async fn poll_settings(&mut self, closing: bool) {
        if let Some(dialog) = &mut self.dialog
            && dialog.saved(closing).await
        {
            self.settings.saved = dialog.draft;
            self.settings.warning = None;
            self.preview_settings(false);
        }
    }

    async fn key(&mut self, event: KeyEvent) -> anyhow::Result<()> {
        if let Some(dialog) = &mut self.dialog {
            if dialog.key(event, &self.settings.path) {
                self.preview_settings(false);
            }
            return Ok(());
        }
        if event.code == KeyCode::F(2) {
            self.preview_settings(true);
            return Ok(());
        }
        if let Some(help) = &mut self.help {
            match event.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::F(1) => self.help = None,
                code => help.navigate(code),
            }
            return Ok(());
        }
        if event.code == KeyCode::F(1) || (event.code == KeyCode::Char('?') && !self.editing()) {
            self.help = Some(self.keyboard_help());
            return Ok(());
        }
        if self.time.open && !self.modal.holds_focus() {
            if self.time.key(event, &mut self.log_viewer) {
                let selected = self.log_viewer.selected();
                self.show_selection(selected).await?;
            }
            return Ok(());
        }
        if !self.modal.holds_focus() && self.save.key(event) {
            return Ok(());
        }
        if event.code == KeyCode::Char('q') && !self.objects.searching() {
            self.emit_down(event).await?;
        } else if self.modal.holds_focus() {
            self.modal.emit_down(event).await?;
        } else if matches!(event.code, KeyCode::Char('f' | 'F')) && !self.objects.searching() {
            self.filter().await?;
        } else if self.objects.holds_focus() {
            self.objects.emit_down(event).await?;
        } else if matches!(event.code, KeyCode::Char('t' | 'T'))
            && !self.json_navigator.holds_focus()
        {
            self.time.open();
        } else if event.code == KeyCode::Esc
            && !self.json_navigator.holds_focus()
            && self.log_viewer.history.query.range.is_some()
        {
            let selected = self.log_viewer.set_range(None);
            self.show_selection(selected).await?;
        } else if matches!(event.code, KeyCode::Char('a' | 'A')) && self.log_viewer.can_toggle() {
            let index = self.log_viewer.toggle();
            self.show_selection(index).await?;
        } else if event.code == KeyCode::Esc
            && self.json_navigator.holds_focus()
            && self.json_navigator.activity.is_some()
        {
            self.json_navigator.emit_down(event).await?;
        } else if event.code == KeyCode::Esc && self.log_viewer.filter_target().is_some() {
            self.apply_filter(None).await?;
        } else if matches!(event.code, KeyCode::Char('o' | 'O')) {
            self.objects.on_focus();
        } else if self.json_navigator.holds_focus() {
            self.json_navigator.emit_down(event).await?;
        } else if self.log_viewer.holds_focus() {
            if event.code == KeyCode::Right {
                self.json_navigator.on_focus();
            } else if self.log_viewer.in_activity()
                && matches!(event.code, KeyCode::PageUp | KeyCode::PageDown)
            {
                self.json_navigator.emit_down(event).await?;
            }
            if self.log_viewer.navigate(event.code) {
                let index = self.log_viewer.selected();
                self.show_selection(index).await?;
            }
        }
        Ok(())
    }

    async fn filter(&mut self) -> anyhow::Result<()> {
        let active = self.log_viewer.filter_target();
        let target = if self.objects.holds_focus() {
            let Some(target) = self.objects.selected() else {
                return Ok(());
            };
            self.objects.close();
            (active != Some((target.0, target.1))).then_some(target)
        } else if self.log_viewer.in_activity()
            && !self.json_navigator.holds_focus()
            && let Some((label, id)) = self.log_viewer.history.group_subject()
            && let Some(source) = self.objects.source(label)
        {
            (active != Some((label, id))).then_some((label, id, source))
        } else if let (Some(label), Some(id), Some(source)) = (
            self.selected_label,
            self.json_navigator.selected_id(),
            self.json_navigator.source,
        ) {
            (active != Some((label, id))).then_some((label, id, source))
        } else if active.is_some() && !self.json_navigator.holds_focus() {
            None
        } else {
            return Ok(());
        };
        self.apply_filter(target).await
    }

    async fn apply_filter(
        &mut self,
        target: Option<(ServerLabel, u64, ObjectSource)>,
    ) -> anyhow::Result<()> {
        self.objects
            .follow_filter(target.map(|(label, id, _)| (label, id)))
            .await;
        let index = self
            .log_viewer
            .filter(target.map(|(label, id, _)| (label, id)));
        self.show_selection(index).await
    }

    async fn show_selection(&mut self, index: Option<usize>) -> anyhow::Result<()> {
        if let Some(index) = index {
            self.select(index).await?;
        } else {
            self.selected_label = None;
            self.json_navigator.clear();
        }
        Ok(())
    }

    async fn select(&mut self, index: usize) -> anyhow::Result<()> {
        if let Some(selection) = self.log_viewer.details(index) {
            let label = selection.label;
            self.selected_label = Some(label);
            self.json_navigator.source = self.objects.source(label);
            self.json_navigator.filter_id = self.log_viewer.filter_target().map(|(_, id)| id);
            self.json_navigator.activity = selection.activity;
            self.json_navigator.scope = selection.scope;
            self.json_navigator
                .callback(json_navigator::events::SetItem(selection.item))
                .await?;
        }
        Ok(())
    }

    async fn ingest(&mut self, label: ServerLabel, timestamp: i64, items: Vec<OutputItem>) -> bool {
        let mut moved = false;
        for item in items {
            moved |= self
                .log_viewer
                .push(&mut self.objects, label, timestamp, item)
                .await;
        }
        moved
    }

    async fn receive(
        &mut self,
        output: OrderedOutput,
        target: &mut ServerLabel,
    ) -> anyhow::Result<bool> {
        let OrderedOutput {
            label,
            timestamp_ms,
            outputs,
            ..
        } = output;
        let mut output_items = vec![];
        self.objects.invalidate();

        for output in &*outputs {
            match output {
                HandlerOutput::Connected | HandlerOutput::Disconnected { .. } => {
                    self.log_viewer.history.reset_session(label);
                }
                HandlerOutput::Messages(messages) => {
                    output_items
                        .extend(messages.iter().map(|msg| OutputItem::Message(msg.clone())));
                }
                HandlerOutput::Packets(packets) => {
                    output_items.extend(packets.iter().map(|pkt| OutputItem::Packet(pkt.clone())));
                }
                HandlerOutput::Requests(requests) => {
                    for req in requests {
                        if let Request::InitChoice(items, _) = &req {
                            *target = label;
                            self.help = None;
                            self.emit_down(ChoicesEvent(items.clone())).await?;
                        }
                    }
                }
            }
        }

        Ok(self.ingest(label, timestamp_ms, output_items).await)
    }

    fn poll_history(&mut self) -> bool {
        let moved = self.log_viewer.poll();
        if self.time.waiting
            && !self.log_viewer.history.searching()
            && self.help.is_none()
            && self.dialog.is_none()
            && !self.modal.opened()
        {
            return self.time.submit(&mut self.log_viewer) || moved;
        }
        moved
    }

    #[cfg(all(
        test,
        any(
            feature = "barony",
            feature = "mindustry",
            feature = "terraria",
            feature = "windward",
            feature = "uo",
            feature = "oa",
            feature = "wow-wotlk"
        )
    ))]
    async fn append(
        &mut self,
        label: ServerLabel,
        timestamp: i64,
        items: Vec<OutputItem>,
    ) -> anyhow::Result<()> {
        if self.ingest(label, timestamp, items).await {
            let selected = self.log_viewer.selected();
            self.show_selection(selected).await?;
        }
        Ok(())
    }

    pub fn handle_run(
        broadcast_rx: async_broadcast::Receiver<OrderedOutput>,
        echo_senders: Arc<HashMap<ServerLabel, Sender<Echo>>>,
        shutdown: CancellationToken,
        context: SharedContext,
    ) -> Task {
        tokio::spawn(async move {
            let mut app = App::new("TENTACLI");
            app.settings = SettingsFile::load();
            use crate::plugins::utils::recording::{Recorder, Settings};
            app.save.recorder = context.read().await.get::<Arc<Recorder>>().cloned();
            app.log_viewer.history.settings = match &app.save.recorder {
                Some(recorder) => recorder.settings.clone(),
                None => Settings::load()?,
            };
            app.objects = Objects::new(context);
            app.echo_senders = echo_senders.clone();
            app.shutdown = shutdown.clone();

            let mut ordered_rx = OrderedReceiver::new(broadcast_rx);
            let emitter = Arc::new(AsyncEventEmitter::new());

            app.event_system = EventSystem::new(emitter.clone());
            app.register_all(emitter.clone()).await?;

            let mut reader = EventStream::new();
            // RAII guard: ensures the terminal is restored on any exit
            let mut guard = TerminalGuard { mouse: false };
            let mut terminal = ratatui::init();
            let mut ticker = tokio::time::interval(Duration::from_millis(25));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut target: ServerLabel = "";
            let mut next_event = reader.next().fuse();
            // The packet list consumes every row. Only format the selected
            // packet for the next screen refresh or key press during a burst.
            let mut selection_dirty = false;

            'ui: loop {
                let mut all_echoes: Vec<Echo> = app.try_update_all().await?;
                guard.capture_mouse(
                    app.dialog.is_none()
                        && (app.help.is_some()
                            || (app.objects.holds_focus()
                                && !app.modal.holds_focus()
                                && !app.save.open)),
                )?;

                tokio::select! {
                    _ = shutdown.cancelled() => {
                        break;
                    },

                    Some(Ok(event)) = &mut next_event => {
                        next_event = reader.next().fuse();
                        if std::mem::take(&mut selection_dirty) {
                            let selected = app.log_viewer.selected();
                            app.show_selection(selected).await?;
                        }
                        match event {
                            Event::Key(event) if event.kind != KeyEventKind::Release => app.key(event).await?,
                            Event::Mouse(event) if guard.mouse => match &mut app.help {
                                Some(help) => help.mouse(event),
                                None => app.objects.mouse(event),
                            },
                            _ => {}
                        }
                    },
                    scheduled = ticker.tick() => {
                        app.save.poll(false).await;
                        app.poll_settings(false).await;
                        selection_dirty |= app.poll_history();
                        if std::mem::take(&mut selection_dirty) {
                            let selected = app.log_viewer.selected();
                            app.show_selection(selected).await?;
                        }
                        app.objects.tick();
                        terminal.draw(|frame| {
                            app.render(frame, frame.area());
                        })?;
                        // A slow frame can leave the next tick ready before any
                        // pending packets have been consumed. Give input a turn.
                        if scheduled.elapsed() >= ticker.period() {
                            ticker.reset();
                        }
                    },
                    result = ordered_rx.recv() => {
                        // Drain ready notifications together, without waiting to fill a
                        // batch. Yield to input and drawing even under continuous load.
                        let started = std::time::Instant::now();
                        let ready = std::iter::once(result).chain(std::iter::from_fn(|| {
                            ordered_rx.recv().now_or_never()
                        }));
                        for result in ready.take(64) {
                            match result {
                                Ok(value) => selection_dirty |= app.receive(value, &mut target).await?,
                                Err(async_broadcast::RecvError::Overflowed(n)) => app.missed += n,
                                Err(async_broadcast::RecvError::Closed) => break 'ui,
                            }
                            if started.elapsed() >= Duration::from_millis(3) {
                                break;
                            }
                        }
                    },
                }

                if !all_echoes.is_empty()
                    && let Some(sender) = echo_senders.get(target)
                {
                    for echo in all_echoes.drain(..) {
                        sender.send(echo).await?;
                    }
                }
            }

            app.save.poll(true).await;
            app.poll_settings(true).await;
            Ok(())
        })
    }
}

impl WithEventSystem for App {
    fn event_system(&mut self) -> &mut EventSystem {
        &mut self.event_system
    }
}

impl EventHandler<ExclusionsChanged> for App {
    async fn callback(&mut self, _: ExclusionsChanged) -> anyhow::Result<Vec<Echo>> {
        self.objects.refilter_events();
        self.log_viewer.set_exclusions(self.objects.exclusions());
        if self.log_viewer.in_activity() {
            let selected = self.log_viewer.selected();
            self.show_selection(selected).await?;
        }
        Ok(vec![])
    }
}

impl EventHandler<ClearFilter> for App {
    async fn callback(&mut self, _: ClearFilter) -> anyhow::Result<Vec<Echo>> {
        self.apply_filter(None).await?;
        Ok(vec![])
    }
}

impl EventHandler<KeyEvent> for App {
    async fn callback(&mut self, event: KeyEvent) -> anyhow::Result<Vec<Echo>> {
        if let KeyCode::Char('q') = event.code {
            for sender in self.echo_senders.values() {
                let _ = sender.send(Echo::Drop).await;
            }

            self.shutdown.cancel();
        }

        Ok(vec![])
    }
}

events_runtime! {
    impl EventsRuntime for App {
        local_events = [ClearFilter, ExclusionsChanged, KeyEvent];
        children = [modal, objects, json_navigator];
    }
}

impl App {
    fn render(&mut self, frame: &mut Frame, rect: Rect) {
        let settings = self
            .dialog
            .as_ref()
            .map_or(self.settings.saved, |dialog| dialog.draft);
        self.render_ui(frame, rect, &settings);
        settings.general.theme.apply(frame.buffer_mut(), rect);
    }

    fn render_ui(&mut self, frame: &mut Frame, rect: Rect, settings: &Settings) {
        frame.render_widget(Clear, rect);
        frame.render_widget(Block::default().style(Style::default().bg(BLACK_BG)), rect);
        // --------LOG OUTPUT------------------------------------------
        // |                  |                   |                   |
        // |                  |                   |                   |
        // |                  |                   |                   |
        // |                  |                   |                   |
        // |                  |                   |                   |
        // |------------STATS-|                   |                   |
        // |                  |                   |                   |
        // |                  |                   |                   |
        // |                  |                   |                   |
        // ------------------------------------------------------------

        let [left_column, right_column] = split_horizontal(
            rect.inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            Values::Percentages([40, 60]),
        );

        let info = Line::from(vec![
            Span::raw(format!("{} v{}", self.app_name, env!("CARGO_PKG_VERSION")))
                .fg(APP_TITLE_FG)
                .add_modifier(Modifier::BOLD),
        ]);

        let hint_area = Rect {
            x: rect.x + 1,
            y: rect.y + rect.height.saturating_sub(1),
            width: rect.width.saturating_sub(2),
            height: 1,
        };

        let mut controls = Line::default();
        let editing = self.editing();
        if editing || !HELP.append(&mut controls, hint_area.width) {
            F1_HELP.append(&mut controls, hint_area.width);
        }
        SETTINGS.append(&mut controls, hint_area.width);
        QUIT.hint_if(!editing && !self.save.open && self.help.is_none())
            .append(&mut controls, hint_area.width);
        let remaining = hint_area.width.saturating_sub(controls.width() as u16);
        let mut hints = controls.spans;
        hints.extend(self.save.hint(
            remaining,
            self.help.is_none() && !self.modal.opened() && !self.time.open,
        ));
        let history = &self.log_viewer.history;
        if let Some(error) = &history.error {
            hints.push(Span::raw(format!("  {error}")).fg(Color::LightRed));
        }
        if self.missed > 0 {
            hints.push(
                Span::raw(format!("  {} UI updates missed", self.missed)).fg(Color::LightRed),
            );
        }
        if history.discarded() > 0 {
            hints.push(
                Span::raw(format!("  {} older entries expired", history.discarded()))
                    .fg(Color::Yellow),
            );
        }
        let hints = if self.dialog.is_some() {
            let path = Line::from(self.settings.path.to_string_lossy()).fg(MUTED);
            if path.width() > usize::from(hint_area.width) {
                path.right_aligned()
            } else {
                path
            }
        } else if let Some(warning) = &self.settings.warning {
            Line::from(format!(" F2  {warning}")).fg(Color::LightRed)
        } else {
            Line::from(hints)
        };
        let mut block = Block::bordered().border_set(border::EMPTY);
        if hints.width() + info.width() < usize::from(hint_area.width) {
            block = block.title_bottom(info.right_aligned());
        }
        frame.render_widget(block, rect);
        frame.render_widget(hints, hint_area);

        let modal_layout = center(rect, Constraint::Percentage(70), Constraint::Percentage(70));

        self.log_viewer.render(frame, left_column, settings);
        self.json_navigator.render(frame, right_column, settings);
        let focused = if self.json_navigator.holds_focus() {
            JsonNavigator::layout(right_column)[0]
        } else {
            LogViewer::layout(left_column)[0]
        };
        panel_focus(frame, focused, settings.general);

        let objects_layout = || {
            let width = rect.width.saturating_mul(88) / 100;
            center(
                rect,
                Constraint::Length(width.min(176)),
                Constraint::Percentage(80),
            )
        };
        if let Some(dialog) = &mut self.dialog {
            match dialog.tab() {
                Tab::General => {
                    if self.objects.holds_focus() {
                        self.objects.preview(
                            frame,
                            objects_layout(),
                            self.objects.group(),
                            settings,
                        );
                    }
                }
                Tab::Hex => Group::Json.highlight(frame, JsonNavigator::layout(right_column)[1]),
                Tab::Observer => {
                    let area = objects_layout();
                    self.objects.preview(frame, area, Group::Observer, settings);
                    Group::Observer.highlight(frame, area);
                }
            }
            dialog.render(frame, rect);
            return;
        }
        if let Some(help) = &mut self.help {
            let anchor = if self.modal.opened() {
                modal_layout
            } else if self.time.open {
                time::TimeDialog::area(rect)
            } else if self.save.open {
                save::Save::area(rect)
            } else {
                objects_layout()
            };
            let popup = Help::layout(rect, anchor);
            // Preview the selected view without sending keys or transferring focus.
            let target = match help.group() {
                Group::Log | Group::Activity => Some(LogViewer::layout(left_column)[0]),
                Group::Json => Some(JsonNavigator::layout(right_column)[0]),
                Group::Viewer | Group::Observer | Group::Search | Group::Exclusions => {
                    let area = objects_layout();
                    self.objects.preview(frame, area, help.group(), settings);
                    Some(area)
                }
                Group::Time => {
                    let mut area = time::TimeDialog::area(rect);
                    area.y = area.y.min(popup.y.saturating_sub(2).max(rect.y));
                    self.time
                        .render(frame, area, self.log_viewer.history.times());
                    Some(area)
                }
                Group::Save => {
                    let mut area = save::Save::area(rect);
                    if !self.save.open {
                        area.y = area.y.min(popup.y.saturating_sub(2).max(rect.y));
                    }
                    self.save.render(frame, area);
                    Some(area)
                }
                Group::Choices => {
                    self.modal.render(frame, modal_layout, settings);
                    Some(modal_layout)
                }
                Group::Global => None,
            };
            help.render(frame, popup, target);
            return;
        }
        if self.objects.holds_focus() {
            self.objects.render(frame, objects_layout(), settings);
        }
        // Server choices take precedence over browsing.
        if self.save.open {
            self.save.render(frame, save::Save::area(rect));
        }
        if self.time.open {
            self.time.render(
                frame,
                time::TimeDialog::area(rect),
                self.log_viewer.history.times(),
            );
        }
        self.modal.render(frame, modal_layout, settings);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub enum OutputItem {
    Message(Message),
    Packet(Packet),
}

struct TerminalGuard {
    mouse: bool,
}

impl TerminalGuard {
    // Keep normal terminal selection available outside the object window.
    fn capture_mouse(&mut self, enabled: bool) -> std::io::Result<()> {
        if enabled != self.mouse {
            if enabled {
                crossterm::execute!(std::io::stdout(), EnableMouseCapture)?;
            } else {
                crossterm::execute!(std::io::stdout(), DisableMouseCapture)?;
            }
            self.mouse = enabled;
        }
        Ok(())
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = self.capture_mouse(false);
        ratatui::restore();
    }
}
