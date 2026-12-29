//! Contextual keyboard help. Tabs stay in the same order regardless of focus.

use crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Frame;
use ratatui::layout::{Constraint, Margin, Position, Rect};
use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use super::shortcuts::{FULLSCREEN, PANELS, Shortcut, hints, shortcut};
use crate::plugins::ui::tui::layout::center;
use crate::plugins::ui::tui::theme::{
    BLACK_BG, DIVIDER, EXCLUDED_FG, FOCUS_BG, HEADER_FG, MATCH_BG, MUTED, PANEL_BG, PIN_FG, ROW_BG,
    mark_border,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Log,
    Activity,
    Json,
    Hex,
    Viewer,
    Observer,
    Search,
    Exclusions,
    Time,
    Save,
    Choices,
    Global,
}

impl Group {
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Log => ("Log Viewer", "Log"),
            Self::Activity => ("Activity", "Activity"),
            Self::Json => ("JSON Navigator", "JSON"),
            Self::Hex => ("HEX Viewer", "HEX"),
            Self::Viewer => ("Object Viewer", "Viewer"),
            Self::Observer => ("Object Observer", "Observer"),
            Self::Search => ("Object search", "Search"),
            Self::Exclusions => ("Exclusions", "Excluded"),
            Self::Time => ("Time navigation", "Time"),
            Self::Save => ("Save session", "Save"),
            Self::Choices => ("Server choices", "Choices"),
            Self::Global => ("Global", "Global"),
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Log | Self::Activity => PIN_FG,
            Self::Json | Self::Hex => FOCUS_BG,
            Self::Viewer => Color::Rgb(164, 222, 141),
            Self::Observer => Color::Rgb(197, 167, 255),
            Self::Search => MATCH_BG,
            Self::Exclusions => EXCLUDED_FG,
            Self::Time => Color::Rgb(255, 180, 108),
            Self::Save => Color::Rgb(125, 213, 252),
            Self::Choices => Color::Rgb(251, 164, 207),
            Self::Global => HEADER_FG,
        }
    }

    pub(super) fn highlight(self, frame: &mut Frame, area: Rect) {
        if area.is_empty() {
            return;
        }
        let buffer = frame.buffer_mut();
        // ANSI dim leaves bright selection backgrounds intact. Terminal palette colors
        // have no known RGB value, so use a muted neutral for those instead.
        let dim = |color, fallback| match color {
            Color::Rgb(r, g, b) => Color::Rgb(r / 2, g / 2, b / 2),
            Color::Black => Color::Black,
            _ => fallback,
        };
        for pos in buffer.area.positions() {
            if !area.contains(pos) {
                let cell = &mut buffer[pos];
                cell.fg = dim(cell.fg, Color::Rgb(84, 99, 118));
                cell.bg = dim(cell.bg, BLACK_BG);
            }
        }

        mark_border(frame, area, self.color(), true);
    }
}

struct Section {
    group: Group,
    keys: Vec<Shortcut>,
    tab: Rect,
    page: usize,
}

impl Section {
    // Pack whole shortcuts into pages. Wrapping a description must not separate it from its key.
    fn commands(&mut self, frame: &mut Frame, header: Rect, body: Rect) -> bool {
        let color = self.group.color();
        let name = self.group.labels().0;
        frame.render_widget(Line::from(name).fg(color).bold(), header);
        if body.is_empty() || self.keys.is_empty() {
            return false;
        }
        let key_width = self
            .keys
            .iter()
            .map(|k| k.key.chars().count())
            .max()
            .unwrap_or(0) as u16;
        let split = if body.width >= 24 {
            (key_width + 2).max(11.min(body.width / 3))
        } else {
            0
        };
        let width = body.width - split;
        let mut pages = vec![0];
        let mut used = 0;
        let mut rows = Vec::with_capacity(self.keys.len());
        for (i, key) in self.keys.iter().enumerate() {
            let label = Span::raw(key.key).fg(color).bold();
            let mut line = Line::default();
            if split == 0 {
                line.spans.extend([label.clone(), Span::raw("  ")]);
            }
            line.push_span(Span::raw(key.description).fg(HEADER_FG));
            let text = Paragraph::new(line).wrap(Wrap { trim: true });
            let height = (text.line_count(width) as u16).min(body.height);
            if used + height > body.height {
                pages.push(i);
                used = 0;
            }
            used += height;
            rows.push((label, text, height));
        }
        self.page = self.page.min(pages.len() - 1);
        let start = pages[self.page];
        let end = pages.get(self.page + 1).copied().unwrap_or(rows.len());
        if pages.len() > 1 {
            let range = Line::from(format!("{}–{} / {}", start + 1, end, rows.len())).fg(MUTED);
            let len = range.width() as u16;
            if name.len() + range.width() < usize::from(header.width) {
                frame.render_widget(range, Rect::new(header.right() - len, header.y, len, 1));
            }
        }
        let spaced = pages.len() == 1 && used + rows.len() as u16 <= body.height;
        let mut y = body.y;
        for (key, text, height) in rows.into_iter().take(end).skip(start) {
            if split > 0 {
                frame.render_widget(key, Rect::new(body.x, y, split, 1));
            }
            frame.render_widget(text, Rect::new(body.x + split, y, width, height));
            y += height + u16::from(spaced);
        }
        pages.len() > 1
    }
}

#[derive(Default)]
pub struct Help {
    sections: Vec<Section>,
    active: usize,
    area: Rect,
    sidebar: Rect,
}

impl Help {
    pub fn section(
        &mut self,
        group: Group,
        keys: impl IntoIterator<Item = Shortcut>,
        focused: bool,
    ) {
        if focused {
            self.active = self.sections.len();
        }
        let mut keys: Vec<_> = keys
            .into_iter()
            .filter(|k| !k.description.is_empty())
            .collect();
        match group {
            Group::Log | Group::Activity | Group::Json | Group::Hex => {
                keys.extend([FULLSCREEN, PANELS])
            }
            Group::Viewer | Group::Observer => keys.push(FULLSCREEN),
            _ => {}
        }
        self.sections.push(Section {
            group,
            keys,
            tab: Rect::default(),
            page: 0,
        });
    }

    pub fn group(&self) -> Group {
        self.sections[self.active].group
    }

    pub fn mouse(&mut self, event: MouseEvent) {
        let point = Position::new(event.column, event.row);
        if !self.area.contains(point) {
            return;
        }
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(i) = self.sections.iter().position(|s| s.tab.contains(point)) {
                    self.active = i;
                }
            }
            MouseEventKind::ScrollUp if self.sidebar.contains(point) => self.navigate(KeyCode::Up),
            MouseEventKind::ScrollDown if self.sidebar.contains(point) => {
                self.navigate(KeyCode::Down)
            }
            MouseEventKind::ScrollUp => self.navigate(KeyCode::PageUp),
            MouseEventKind::ScrollDown => self.navigate(KeyCode::PageDown),
            _ => {}
        }
    }

    pub fn navigate(&mut self, key: KeyCode) {
        let n = self.sections.len();
        match key {
            KeyCode::Up | KeyCode::BackTab => self.active = (self.active + n - 1) % n,
            KeyCode::Down | KeyCode::Tab => self.active = (self.active + 1) % n,
            KeyCode::Home => self.active = 0,
            KeyCode::End => self.active = n - 1,
            KeyCode::PageUp | KeyCode::PageDown => {
                let page = &mut self.sections[self.active].page;
                *page = if key == KeyCode::PageUp {
                    page.saturating_sub(1)
                } else {
                    page.saturating_add(1)
                };
            }
            _ => {}
        }
    }

    fn tabs(&mut self, frame: &mut Frame, area: Rect) {
        for section in &mut self.sections {
            section.tab = Rect::default();
        }
        if area.is_empty() {
            return;
        }
        let count = self.sections.len();
        let stride = if area.height as usize >= count * 2 - 1 {
            2
        } else {
            1
        };
        let visible = (area.height as usize).div_ceil(stride).min(count);
        let start = self.active.saturating_sub(visible / 2).min(count - visible);
        let top = area.y
            + area
                .height
                .saturating_sub(((visible - 1) * stride + 1) as u16)
                / 2;
        for (i, section) in self
            .sections
            .iter_mut()
            .enumerate()
            .skip(start)
            .take(visible)
        {
            let (full, short) = section.group.labels();
            let name = if area.width >= 18 { full } else { short };
            let accent = section.group.color();
            let line = if i == self.active {
                Line::from(format!("› {name}"))
                    .fg(PANEL_BG)
                    .bg(accent)
                    .bold()
            } else {
                Line::from(vec![
                    Span::raw("▌ ").fg(accent),
                    Span::raw(name).fg(HEADER_FG),
                ])
                .bg(ROW_BG)
            };
            let y = top + ((i - start) * stride) as u16;
            section.tab = Rect::new(area.x, y, area.width, 1);
            frame.render_widget(line, section.tab);
        }
    }

    // Reserve the same space for previews across groups so mouse targets stay fixed.
    pub fn layout(&self, rect: Rect, anchor: Rect) -> Rect {
        // One blank line between groups, two padding rows and two borders.
        let height = (2 * self.sections.len() as u16 + 3).max(20);
        let mut area = center(
            rect,
            Constraint::Length(rect.width.saturating_sub(4).min(84)),
            Constraint::Length(rect.height.saturating_sub(6).clamp(7, height)),
        );
        if rect.height >= 12 {
            // Time and Save need four rows for their fields, eleven for the full form.
            let preview = rect.height.saturating_sub(area.height + 2).clamp(4, 11);
            area.y = area
                .y
                .max(rect.y + preview + 1)
                .max(anchor.y + 2)
                .min(rect.bottom() - 8);
            area.height = area.height.min(rect.bottom() - area.y - 1);
        }
        area
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect, target: Option<Rect>) {
        if let Some(target) = target {
            self.group().highlight(frame, target);
        }
        self.area = area;
        let body = area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        if body.is_empty() {
            return;
        }
        let width = body.width;
        let tabs_width = match width {
            60.. => 21,
            30.. => 13,
            _ => 0,
        };
        let pad = u16::from(width >= 60) + u16::from(width >= 24);
        let gap = u16::from(body.height >= 10);
        let header = Rect::new(
            body.x + tabs_width + pad,
            body.y + u16::from(body.height >= 17),
            width.saturating_sub(tabs_width + 2 * pad),
            1,
        );
        let content = Rect::new(
            header.x,
            header.y + 1 + gap,
            header.width,
            body.bottom().saturating_sub(header.y + 1 + gap),
        );

        frame.render_widget(Clear, area);
        frame.render_widget(Block::default().bg(PANEL_BG), area);
        self.sidebar = Rect::new(body.x, body.y, tabs_width, body.height);
        frame.render_widget(
            Block::default().borders(Borders::RIGHT).fg(DIVIDER),
            self.sidebar,
        );
        self.tabs(
            frame,
            Rect::new(
                body.x + 1,
                body.y,
                tabs_width.saturating_sub(3),
                body.height,
            ),
        );
        let paged = self.sections[self.active].commands(frame, header, content);
        let controls = if paged && width < 40 {
            Line::from(if width >= 28 {
                " ↑↓ Group  PgUp/Dn Page  Esc "
            } else {
                " ↑↓  PgUp/Dn  Esc "
            })
            .fg(HEADER_FG)
            .centered()
        } else {
            hints(
                [
                    shortcut("↑↓", "Group"),
                    shortcut("Esc", "Close"),
                    shortcut("PgUp/Dn", "Scroll").hint_if(paged),
                    shortcut("Tab/Shift+Tab", "Cycle"),
                    shortcut("Home/End", "First/last"),
                ],
                width,
            )
        };
        let title = if width >= 24 {
            " Keyboard shortcuts "
        } else {
            " Help "
        };
        let mut block = dialog_frame(title, controls);
        if width >= 32 {
            block = block.title(
                Line::from(format!(" {} / {} ", self.active + 1, self.sections.len()))
                    .fg(MUTED)
                    .right_aligned(),
            );
        }
        frame.render_widget(block, area);
    }
}

pub(super) fn dialog_frame(title: &'static str, controls: Line<'static>) -> Block<'static> {
    Block::bordered()
        .border_set(border::ROUNDED)
        .border_style(Style::new().fg(DIVIDER))
        .title(Line::from(title).fg(HEADER_FG).bold())
        .title_bottom(controls)
}
