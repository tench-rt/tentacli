use chrono::{Local, NaiveDate, NaiveTime, TimeZone, Timelike};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::prelude::{Line, Span, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{Block, Clear, Padding, Paragraph};

use crate::plugins::ui::tui::components::log_viewer::{LogViewer, TimeRange};
use crate::plugins::ui::tui::components::shortcuts::{Shortcut, hints, shortcut};
use crate::plugins::ui::tui::layout::center;
use crate::plugins::ui::tui::theme::{
    EXCLUDED_FG, HEADER_BG, HEADER_FG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, ROW_BG,
};

const FORMAT: &str = "Use HH:MM or HH:MM:SS.mmm";

// Use the precision the user entered for inclusive upper bounds. An end of
// 09:30 includes the whole minute, and 09:30:12 includes the whole second.
fn parse(text: &str, reference: TimeRange, upper: bool) -> Result<i64, &'static str> {
    let first = Local
        .timestamp_millis_opt(reference.start)
        .single()
        .ok_or("Invalid log date")?;
    let last = Local
        .timestamp_millis_opt(reference.end)
        .single()
        .ok_or("Invalid log date")?;
    let (date, clock) = match text.trim().split_once(' ') {
        Some((day, clock)) => (
            Some(
                NaiveDate::parse_from_str(day, "%Y-%m-%d")
                    .map_err(|_| "Use YYYY-MM-DD before the time")?,
            ),
            clock.trim(),
        ),
        None => (None, text.trim()),
    };
    let (format, precision) = if let Some((_, fraction)) = clock.split_once('.') {
        if !(1..=3).contains(&fraction.len()) || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FORMAT);
        }
        ("%H:%M:%S%.f", 10_i64.pow(3 - fraction.len() as u32))
    } else if clock.matches(':').count() == 2 {
        ("%H:%M:%S", 1_000)
    } else {
        ("%H:%M", 60_000)
    };
    let clock = NaiveTime::parse_from_str(clock, format).map_err(|_| FORMAT)?;
    if clock.nanosecond() >= 1_000_000_000 {
        return Err(FORMAT);
    }
    let mut day = date.unwrap_or(first.date_naive());
    // Choose the closest occurrence to the retained history across midnight.
    // A partial minute that includes the first row still belongs to day one.
    if date.is_none() && clock < first.time() && day < last.date_naive() {
        let next = day.succ_opt().ok_or("Invalid log date")?;
        let before = first.naive_local() - day.and_time(clock);
        let after = next.and_time(clock) - last.naive_local();
        if before.num_milliseconds() >= precision && (upper || after < before) {
            day = next;
        }
    }
    let local = Local.from_local_datetime(&day.and_time(clock));
    let stamp = if upper {
        local.latest()
    } else {
        local.earliest()
    }
    .ok_or("This local time does not exist")?;
    Ok(stamp.timestamp_millis() + if upper { precision - 1 } else { 0 })
}

#[derive(Default)]
pub(super) struct TimeDialog {
    pub open: bool,
    fields: [String; 2],
    field: usize,
    error: Option<&'static str>,
    pub waiting: bool,
}

impl TimeDialog {
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub fn shortcuts(&self) -> [Shortcut; 5] {
        [
            shortcut(
                "Enter",
                if self.fields[1].trim().is_empty() {
                    "Jump"
                } else {
                    "Apply"
                },
            )
            .explain("Jump to a time or apply both bounds"),
            shortcut("Tab", "Field").explain("Switch fields (also ↑ or ↓)"),
            shortcut("Esc", "Cancel"),
            shortcut("Ctrl+U", "Clear field"),
            shortcut("Backspace", "Delete the last character").hint_if(false),
        ]
    }

    pub fn key(&mut self, key: KeyEvent, log: &mut LogViewer) -> bool {
        self.error = None;
        self.waiting = false;
        let text = &mut self.fields[self.field];
        match key.code {
            KeyCode::Esc => self.open = false,
            KeyCode::Tab | KeyCode::BackTab => self.field ^= 1,
            KeyCode::Up => self.field = 0,
            KeyCode::Down => self.field = 1,
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => text.clear(),
            KeyCode::Char(ch)
                if text.len() < 23 && (ch.is_ascii_digit() || ":.- ".contains(ch)) =>
            {
                text.push(ch)
            }
            KeyCode::Enter => return self.submit(log),
            _ => {}
        }
        false
    }

    pub fn submit(&mut self, log: &mut LogViewer) -> bool {
        self.waiting = false;
        match self.apply(log) {
            Ok(()) => {
                self.open = false;
                true
            }
            Err(message) => {
                self.error = Some(message);
                false
            }
        }
    }

    fn apply(&mut self, log: &mut LogViewer) -> Result<(), &'static str> {
        let bounds = log.history.times().ok_or("No history yet")?;
        self.field = 0;
        let start = parse(&self.fields[0], bounds, false)?;
        if self.fields[1].trim().is_empty() {
            if log.history.searching() {
                self.waiting = true;
                return Err("Searching older pages…");
            }
            log.jump(start)?;
        } else {
            self.field = 1;
            let end = parse(&self.fields[1], TimeRange { start, ..bounds }, true)?;
            if end < start {
                return Err("End must be at or after start");
            }
            log.set_range(Some(TimeRange { start, end }));
        }
        Ok(())
    }

    pub fn area(rect: Rect) -> Rect {
        center(rect, Constraint::Length(66), Constraint::Length(11))
    }

    pub fn render(&self, frame: &mut Frame, area: Rect, bounds: Option<TimeRange>) {
        let width = area.width.saturating_sub(6) as usize;
        let compact = width < 57;
        let mut lines = Vec::new();
        if area.height >= 8 {
            let bounds = bounds
                .map(|span| span.label(!compact))
                .unwrap_or_else(|| "Waiting for packets…".into());
            lines.push(Line::from(vec![
                Span::raw("History  ").fg(MUTED),
                Span::raw(bounds).fg(HEADER_FG),
            ]));
        }
        if area.height >= 10 {
            lines.push(Line::default());
        }
        for (i, label) in ["From", "To"].iter().enumerate() {
            let active = self.field == i;
            let value = &self.fields[i];
            let field = if value.is_empty() {
                if i == 0 { "HH:MM:SS.mmm" } else { "optional" }
            } else {
                value
            };
            let field_width = width.saturating_sub(9);
            let cursor = if active { "▏" } else { "" };
            let skip = field.len().saturating_sub(field_width.saturating_sub(1));
            lines.push(Line::from(vec![
                Span::raw(format!("{} {label:<6}", if active { "›" } else { " " }))
                    .fg(if active { PIN_FG } else { MUTED })
                    .bold(),
                Span::raw(format!(
                    " {visible:<field_width$}",
                    visible = if value.is_empty() {
                        format!("{cursor}{}", &field[skip..])
                    } else {
                        format!("{}{cursor}", &field[skip..])
                    }
                ))
                .fg(if value.is_empty() { MUTED } else { HEADER_FG })
                .bg(if active { HEADER_BG } else { ROW_BG }),
            ]));
        }
        if area.height >= 10 {
            lines.push(Line::default());
        }
        if let Some(error) = self.error {
            lines.push(Line::from(error).fg(if self.waiting { MUTED } else { EXCLUDED_FG }));
        } else if compact {
            lines.push(Line::from("From = jump · Both = range").fg(MUTED));
        } else {
            lines.push(
                Line::from("Enter a start time to jump. Add an end time to filter.").fg(HEADER_FG),
            );
        }
        if area.height >= 9 {
            lines.push(
                Line::from(if compact {
                    "HH:MM  or  HH:MM:SS.mmm"
                } else {
                    "Local time  ·  [YYYY-MM-DD] HH:MM[:SS[.mmm]]"
                })
                .fg(MUTED),
            );
        }
        let block = Block::bordered()
            .border_set(border::ROUNDED)
            .border_style(MATCH_BG)
            .bg(PANEL_BG)
            .padding(Padding::new(2, 2, u16::from(area.height >= 11), 0))
            .title(Line::from(" Time navigation ").fg(HEADER_FG).bold())
            .title_bottom(hints(self.shortcuts(), area.width.saturating_sub(2)));
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }
}
