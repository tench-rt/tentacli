use ratatui::Frame;
use ratatui::layout::{Constraint, Margin, Rect};
use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use super::{Dialog, Focus, OptionKey, Tab};
use crate::plugins::ui::tui::components::help::{Group, dialog_frame};
use crate::plugins::ui::tui::components::shortcuts::{hints, shortcut};
use crate::plugins::ui::tui::layout::center;
use crate::plugins::ui::tui::theme::{
    DIVIDER, EXCLUDED_FG, FOCUS_BG, HEADER_BG, HEADER_FG, MUTED, PANEL_BG, ROW_BG, focus_style,
};

impl Tab {
    fn label(self) -> (&'static str, Color) {
        match self {
            Self::General => ("General", Group::Global.color()),
            Self::Hex => ("HEX", Group::Json.color()),
            Self::Observer => ("Object Observer", Group::Observer.color()),
            Self::Layout => ("Layout", Group::Log.color()),
        }
    }
}

impl Dialog {
    fn controls(&self, width: u16) -> Line<'static> {
        let editing = self.editor.is_some();
        let button = self.focus != Focus::Options;
        let action = match self.focus {
            Focus::Options if editing => "Apply",
            Focus::Options => "Edit",
            Focus::Reset => "Reset",
            Focus::Save => "Save",
        };
        if width < 27 {
            let keys = match width {
                17.. if button => format!("Space/Enter {action}"),
                23.. => format!("Space {action}  Enter Save"),
                19.. if !editing => "Space Enter Tab Esc".into(),
                15.. => "Space Enter Esc".into(),
                11.. => "Space Enter".into(),
                3.. => "Esc".into(),
                _ => String::new(),
            };
            return Line::from(keys).fg(HEADER_FG).centered();
        }
        let mut line = hints(
            [
                shortcut(if button { "Space/Enter" } else { "Space" }, action),
                shortcut("Enter", "Save").hint_if(!button),
                shortcut("Esc", "Cancel"),
                shortcut("Tab", "Focus").hint_if(!editing),
            ],
            width,
        );
        let arrows = Span::raw(if editing {
            " ↑↓ Choose "
        } else {
            " ←→ ↑↓ "
        })
        .fg(HEADER_FG);
        if line.width() + arrows.width() <= usize::from(width) {
            line.spans.insert(0, arrows);
        }
        line
    }

    pub fn render(&mut self, frame: &mut Frame, rect: Rect) {
        let width = rect
            .width
            .saturating_sub(2 * u16::from(rect.width >= 32))
            .min(62);
        let height = rect
            .height
            .saturating_sub(2 * u16::from(rect.height >= 14))
            .min(15);
        let mut area = center(rect, Constraint::Length(width), Constraint::Length(height));
        // Keep the tab strip and the first lines of the preview above the dialog.
        if rect.height >= 14 {
            area.y = area.y.max(rect.y + rect.height / 10 + 3);
            area.height = area.height.min(rect.bottom() - area.y - 1);
        }
        let controls = if area.height < 8 && self.error.is_some() {
            // In a short terminal the explanation row doubles as option space.
            Line::from(" Save failed · Enter to retry ")
                .fg(EXCLUDED_FG)
                .bold()
        } else {
            self.controls(width.saturating_sub(2))
        };
        let block = dialog_frame(" Settings ", controls).bg(PANEL_BG);
        let body = block.inner(area).inner(Margin {
            horizontal: u16::from(width >= 24) + u16::from(width >= 50),
            vertical: 0,
        });
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        if body.is_empty() {
            return;
        }

        // Spend spare rows on separators and breathing room only after the
        // selected option, tabs, buttons and explanation have space.
        let tabs = u16::from(body.height >= 2);
        let buttons = u16::from(body.height >= 3 || self.focus != Focus::Options);
        let options = self.tab().options();
        let rows = (body.height - tabs - buttons).min(options.len().max(3) as u16);
        let spare = body.height - tabs - rows - buttons;
        let explanation = spare.min(2);
        let lines = (spare - explanation).min(2);
        let space = spare - explanation - lines;
        let line = |y| Rect::new(body.x, y, body.width, 1);
        let rule = || {
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::new().fg(DIVIDER))
        };
        // Keep the tab strip fixed when the number of options changes.
        let mut y = body.y;
        if tabs > 0 {
            let labels: Vec<_> = self.tabs.iter().map(|tab| tab.label()).collect();
            self.strip.render(frame, line(y), &labels, self.active);
            y += 1;
        }
        if lines == 2 {
            frame.render_widget(rule(), line(y));
            y += 1;
        }
        y += u16::from(space >= 2);
        let start = self
            .row
            .saturating_sub(rows as usize / 2)
            .min(options.len().saturating_sub(rows as usize));
        let mut anchor = body;
        for (i, &option) in options.iter().enumerate().skip(start).take(rows as usize) {
            let cell = self.render_option(frame, line(y), option, i == self.row);
            if i == self.row {
                anchor = cell;
            }
            y += 1;
        }
        let bottom = body.bottom() - buttons;
        let description_y = bottom - explanation - u16::from(space >= 1);
        if lines > 0 {
            frame.render_widget(rule(), line(description_y - 1));
        }
        if explanation > 0 {
            let message = if let Some(error) = &self.error {
                Span::raw(error.as_str()).fg(EXCLUDED_FG).bold()
            } else if self.task.is_some() {
                Span::raw("Saving tui.toml…").fg(MUTED)
            } else {
                match self.focus {
                    Focus::Options => {
                        let option = options[self.row];
                        let full = option.label().1;
                        let lines = Paragraph::new(full)
                            .wrap(Wrap { trim: true })
                            .line_count(body.width);
                        Span::raw(if lines <= explanation as usize {
                            full
                        } else {
                            option.compact().1
                        })
                        .fg(HEADER_FG)
                    }
                    Focus::Reset => {
                        Span::raw("Reset this tab only. Save to keep the changes.").fg(HEADER_FG)
                    }
                    Focus::Save => {
                        Span::raw("Save all tabs to tui.toml and close Settings.").fg(HEADER_FG)
                    }
                }
            };
            frame.render_widget(
                Paragraph::new(message).wrap(Wrap { trim: true }),
                Rect::new(body.x, description_y, body.width, explanation),
            );
        }
        if buttons > 0 {
            self.render_buttons(frame, line(bottom));
        }
        if self.editor.is_some() {
            self.render_choices(frame, body, anchor, options[self.row]);
        }
    }

    fn render_option(
        &self,
        frame: &mut Frame,
        area: Rect,
        option: OptionKey,
        selected: bool,
    ) -> Rect {
        let focused = selected && self.focus == Focus::Options;
        let label = option.label().0;
        let mut value = option.value(self.draft);
        let width = area.width;
        let indent = u16::from(width >= 46);
        if width < 22 {
            value = match value.as_str() {
                "High contrast" => "Contrast".into(),
                "Monochrome" => "Mono".into(),
                _ => value.replace(" ms", "ms"),
            };
        }
        let field = match (width, self.tab()) {
            (44.., _) => 18,
            (28.., Tab::General) => 17,
            (22.., Tab::Observer) => 11,
            (22.., Tab::Hex | Tab::Layout) => 9,
            (19.., _) => 8,
            _ => value.len() as u16,
        }
        .max(value.len() as u16)
        .min(width);
        let x = area.right() - field - width.saturating_sub(46) / 2;
        let key = Rect::new(
            area.x + indent,
            area.y,
            x.saturating_sub(area.x + indent),
            1,
        );
        let cell = Rect::new(x, area.y, field, 1);
        let name = if label.len() + 3 <= key.width as usize {
            label
        } else if key.width < 11 && matches!(option, OptionKey::Duration) {
            "Time"
        } else {
            option.compact().0
        };
        let text = if focused {
            Line::from(format!("❯ {name}")).fg(FOCUS_BG).bold()
        } else {
            Line::from(format!("  {name}")).fg(HEADER_FG)
        };
        frame.render_widget(text, key);
        let value = if field >= value.len() as u16 + 4 {
            format!("[ {value:<w$} ]", w = usize::from(field - 4))
        } else if field >= value.len() as u16 + 2 {
            format!("[{value:<w$}]", w = usize::from(field - 2))
        } else {
            value
        };
        let style = if focused {
            focus_style()
        } else {
            Style::new().fg(HEADER_FG).bg(ROW_BG)
        };
        frame.render_widget(Span::styled(value, style), cell);
        cell
    }

    fn render_buttons(&self, frame: &mut Frame, area: Rect) {
        let button = |label, focus| {
            if self.focus == focus {
                Span::raw(format!("[❯{label} ]")).style(focus_style())
            } else {
                Span::raw(format!("[ {label} ]"))
                    .fg(HEADER_FG)
                    .bg(HEADER_BG)
            }
        };
        let reset = if area.width >= 32 {
            "Restore defaults"
        } else {
            "Reset"
        };
        let controls = if area.width < 18 {
            if self.focus == Focus::Reset {
                button(reset, Focus::Reset)
            } else {
                button("Save", Focus::Save)
            }
            .into()
        } else {
            let gap = if area.width >= 32 { "    " } else { " " };
            Line::from(vec![
                button(reset, Focus::Reset),
                Span::raw(gap),
                button("Save", Focus::Save),
            ])
        };
        frame.render_widget(controls.centered(), area);
    }

    fn render_choices(&self, frame: &mut Frame, body: Rect, anchor: Rect, option: OptionKey) {
        let Some(editor) = &self.editor else { return };
        let count = editor.choices.len();
        let width = body.width.min(20);
        let height = body.height.min(count as u16 + 2);
        let x = anchor
            .x
            .saturating_sub(1)
            .max(body.x)
            .min(body.right() - width);
        let y = anchor
            .y
            .saturating_sub(1)
            .max(body.y)
            .min(body.bottom() - height);
        let area = Rect::new(x, y, width, height);
        frame.render_widget(Clear, area);
        let mut block = Block::default().bg(ROW_BG);
        if height >= 3 && width >= 8 {
            block = block
                .borders(Borders::ALL)
                .border_set(border::ROUNDED)
                .fg(FOCUS_BG);
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let rows = usize::from(inner.height);
        let start = editor
            .selected
            .saturating_sub(rows / 2)
            .min(count.saturating_sub(rows));
        for (i, &choice) in editor.choices.iter().enumerate().skip(start).take(rows) {
            let value = option.value(choice);
            let line = if i == editor.selected {
                Line::from(format!("❯ {value}")).style(focus_style())
            } else {
                Line::from(format!("  {value}")).fg(HEADER_FG)
            };
            frame.render_widget(
                line,
                Rect::new(inner.x, inner.y + (i - start) as u16, inner.width, 1),
            );
        }
    }
}
