use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Paragraph, Row, Scrollbar, ScrollbarState, Table, Wrap,
};
use std::time::Duration;

use super::table::{ObserverRows, cells, column_widths, field_cell, path_height, value_height};
use super::{Objects, Pane};
use crate::plugins::ui::tui::components::help::Group;
use crate::plugins::ui::tui::components::shortcuts::hints;
use crate::plugins::ui::tui::layout::{Values, split_horizontal, split_vertical};
use crate::plugins::ui::tui::settings::{Settings, Theme};
use crate::plugins::ui::tui::theme::{
    ALT_ROW_BG, DIVIDER, EXCLUDED_FG, FOCUS_BG, HEADER_BG, HEADER_FG, MATCH_BG, MUTED, PANEL_BG,
    PIN_FG, ROW_BG, SELECTED_BG, activity_color, excluded_style, match_style, object_style,
};
use crate::plugins::ui::tui::traits::UIComponent;

fn tab(label: &'static str, active: bool, markers: bool) -> Span<'static> {
    if active {
        let text = if markers {
            Span::raw(format!("❯{}", label.trim_start()))
        } else {
            Span::raw(label)
        };
        text.fg(PANEL_BG).bg(FOCUS_BG).bold()
    } else {
        Span::raw(label).fg(HEADER_FG).bg(HEADER_BG)
    }
}

fn stripe(index: usize) -> Color {
    if index.is_multiple_of(2) {
        ROW_BG
    } else {
        ALT_ROW_BG
    }
}

fn header(labels: Vec<&'static str>) -> Row<'static> {
    Row::new(labels).bg(HEADER_BG).fg(HEADER_FG).bold()
}

fn scrollbar(frame: &mut Frame, area: Rect, start: usize, total: usize) {
    let page = area.height as usize;
    if total > page && page > 1 {
        let bar = Scrollbar::default()
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .track_style(Style::new().fg(DIVIDER))
            .thumb_symbol("┃")
            .thumb_style(Style::new().fg(HEADER_FG));
        let mut state = ScrollbarState::new(total - page + 1)
            .viewport_content_length(page)
            .position(start);
        frame.render_stateful_widget(bar, area, &mut state);
    }
}

fn highlight(age: Duration, settings: &Settings) -> Option<Style> {
    let options = settings.object_observer;
    let duration = Duration::from_millis(options.highlight_duration_ms.into());
    if age >= duration {
        return None;
    }
    let t = if options.highlight_animation {
        age.as_secs_f32() / duration.as_secs_f32()
    } else {
        0.0
    };
    let style = match settings.general.theme {
        Theme::Default => Style::new().fg(Color::Rgb(
            255,
            (184.0 + 71.0 * t) as u8,
            (75.0 + 180.0 * t) as u8,
        )),
        // Reduce emphasis in steps on limited palettes. The underline lasts
        // for the full duration, even when the value is on the selected row.
        Theme::HighContrast => Style::new()
            .fg(if t < 0.5 { Color::Yellow } else { Color::White })
            .bg(Color::Black)
            .underlined(),
        Theme::Monochrome if t < 0.5 => Style::new().underlined().reversed(),
        Theme::Monochrome => Style::new().underlined(),
    };
    Some(style.bold())
}

fn position(point: [f32; 3]) -> String {
    point
        .map(|n| {
            if n.fract() == 0.0 {
                n.to_string()
            } else {
                format!("{n:.1}")
            }
        })
        .join(", ")
}

impl UIComponent for Objects {
    fn render(&mut self, frame: &mut Frame, rect: Rect, settings: &Settings) {
        if self.opened {
            self.render_group(frame, rect, self.group(), settings);
        }
    }
}

impl Objects {
    pub fn preview(&mut self, frame: &mut Frame, rect: Rect, group: Group, settings: &Settings) {
        if matches!(group, Group::Viewer | Group::Search) {
            self.refresh_if_due();
        }
        // Rendering a different tab can resize the scrollable panes. Keep the
        // previous viewport for input arriving before the next normal frame.
        let rows = (
            std::mem::take(&mut self.field_rows),
            std::mem::take(&mut self.history_rows),
        );
        let viewport = (
            self.fields_area,
            self.history_area,
            self.page,
            self.pane,
            self.field_scroll,
        );
        let history = self.pins.get(self.current).map(|p| p.history_scroll);
        self.render_group(frame, rect, group, settings);
        (
            self.fields_area,
            self.history_area,
            self.page,
            self.pane,
            self.field_scroll,
        ) = viewport;
        (self.field_rows, self.history_rows) = rows;
        if let Some(offset) = history {
            self.pins[self.current].history_scroll = offset;
        }
    }

    fn render_group(&mut self, frame: &mut Frame, rect: Rect, group: Group, settings: &Settings) {
        self.fields_area = Rect::default();
        self.history_area = Rect::default();
        frame.render_widget(Clear, rect);
        let mut block = Block::bordered()
            .border_set(border::ROUNDED)
            .style(Style::new().fg(HEADER_FG).bg(PANEL_BG))
            .border_style(Style::new().fg(DIVIDER));
        if let Some(timeline) = &self.timeline {
            let title = if timeline.pending.is_some() {
                " TIME · Loading objects… ".into()
            } else if let Some(error) = &timeline.error {
                format!(" {error} ")
            } else if rect.width >= 38 {
                format!(" TIME · {} ", timeline.range.label(false))
            } else {
                " TIME ".into()
            };
            block = block.title(Line::from(title).fg(PIN_FG).bold());
        }
        let area = block.inner(rect);
        frame.render_widget(block, rect);
        if area.width < 26 || area.height < 8 {
            frame.render_widget(
                Paragraph::new("Resize terminal · Esc to close").centered(),
                area,
            );
            return;
        }
        let gap = u16::from(area.height >= 16);
        let body_height = area.height - 3 - 2 * gap;
        let [tabs, summary, body, footer] = split_vertical(
            area.inner(Margin {
                horizontal: 1,
                vertical: 0,
            }),
            Values::Lengths([1, 1 + gap, body_height, 1 + gap]),
        );
        self.render_tabs(frame, tabs, group, settings.general.additional_markers);
        let footer = Rect::new(footer.x, footer.y + gap, footer.width, 1);
        let keys = if group == Group::Exclusions {
            self.render_excluded(frame, summary, body);
            hints(self.excluded_shortcuts(), footer.width)
        } else if group == Group::Observer {
            self.render_observer(frame, summary, body, settings);
            hints(self.observer_shortcuts(), footer.width)
        } else {
            self.render_viewer(frame, summary, body, group == Group::Search);
            if group == Group::Search {
                hints(self.search_shortcuts(), footer.width)
            } else {
                hints(self.viewer_shortcuts(), footer.width)
            }
        };
        frame.render_widget(keys, footer);
    }

    fn render_tabs(&self, frame: &mut Frame, area: Rect, group: Group, markers: bool) {
        if area.width < 40 {
            let title = match group {
                Group::Observer => " Object Observer ",
                Group::Exclusions => " Excluded ",
                _ => " Object Viewer ",
            };
            frame.render_widget(Line::from(tab(title, true, markers)).centered(), area);
            return;
        }
        let short = area.width < 55;
        let excluded = group == Group::Exclusions;
        let count = self.exclusions.len();
        let badge = if count > 0 {
            excluded_style(!excluded)
        } else {
            Style::new().fg(MUTED).bg(ROW_BG).bold()
        };
        let excluded_tab = tab(" Excluded ", excluded, markers);
        let tabs = Line::from(vec![
            tab(
                if short { " Viewer " } else { " Object Viewer " },
                matches!(group, Group::Viewer | Group::Search),
                markers,
            ),
            Span::raw(" "),
            tab(
                if short {
                    " Observer "
                } else {
                    " Object Observer "
                },
                group == Group::Observer,
                markers,
            ),
            Span::raw(format!(" {} ", self.pins.len()))
                .fg(PANEL_BG)
                .bg(PIN_FG)
                .bold(),
            Span::raw(" "),
            Span::styled(" E ", badge),
            if count > 0 {
                excluded_tab.style(excluded_style(excluded))
            } else {
                excluded_tab
            },
            Span::styled(format!(" {count} "), badge),
        ]);
        frame.render_widget(Paragraph::new(tabs).centered().bg(ROW_BG), area);
    }

    fn render_excluded(&mut self, frame: &mut Frame, summary: Rect, body: Rect) {
        self.fields_area = body;
        self.page = body.height.saturating_sub(1) as usize;
        let total = self.exclusions.len();
        let info = if total == 0 {
            " No exclusions".to_string()
        } else {
            format!(
                " {} / {total}  ·  Paused pins {}  ·  Packets stay visible",
                self.excluded_index + 1,
                self.paused.len()
            )
        };
        frame.render_widget(
            Paragraph::new(info).fg(if total > 0 { EXCLUDED_FG } else { MUTED }),
            summary,
        );
        if total == 0 {
            let help = ["X   Exclude an object", "Shift+X   Exclude its type"];
            frame.render_widget(
                Paragraph::new(help.join("\n")).centered().fg(HEADER_FG),
                body,
            );
            return;
        }
        let start = self
            .excluded_index
            .saturating_sub(self.page / 2)
            .min(total.saturating_sub(self.page));
        let wide = body.width >= 70;
        let long_ids = self
            .exclusions
            .entries()
            .any(|(_, id, _, _)| id.is_some_and(|id| id > u32::MAX.into()));
        let mut widths = vec![
            Constraint::Length(1),
            Constraint::Length(if long_ids { 18 } else { 10 }),
            Constraint::Length(if wide { 16 } else { 9 }),
            Constraint::Fill(1),
        ];
        let mut titles = vec!["", "ID", "Type", "Name"];
        if wide {
            widths.push(Constraint::Length(14));
            titles.push("Source");
        }
        let rows = self
            .exclusions
            .entries()
            .enumerate()
            .skip(start)
            .take(self.page)
            .map(|(i, (label, id, kind, name))| {
                let active = i == self.excluded_index;
                let mut cells = vec![
                    Cell::from(if active { "›" } else { " " }),
                    Cell::from(
                        id.map_or_else(|| "All IDs".to_string(), |id| format!("0x{id:08X}")),
                    ),
                    Cell::from(Span::styled(kind, object_style(kind, false))),
                    Cell::from(name),
                ];
                if wide {
                    cells.push(Cell::from(label));
                }
                if active {
                    Row::new(cells).fg(Color::White).bg(SELECTED_BG).bold()
                } else {
                    Row::new(cells).bg(stripe(i))
                }
            });
        frame.render_widget(
            Table::new(rows, widths)
                .header(header(titles))
                .column_spacing(2),
            body,
        );
        scrollbar(
            frame,
            Rect::new(body.x, body.y + 1, body.width, body.height - 1),
            start,
            total,
        );
    }

    fn render_viewer(&mut self, frame: &mut Frame, summary: Rect, body: Rect, editing: bool) {
        self.fields_area = body;
        self.page = body.height.saturating_sub(1) as usize;
        let row = self.rows.get(self.selected);
        let mut info = vec![
            Span::raw(format!(" ◆ {} pinned ", self.pins.len()))
                .fg(PIN_FG)
                .bold(),
            Span::raw(format!("  {}   ", self.kind.unwrap_or("All types")))
                .fg(HEADER_FG)
                .bold(),
        ];
        let searching = editing || !self.search.is_empty();
        if summary.width < 44 {
            info.clear();
            if !searching {
                info.push(Span::raw(format!("{}  ", self.kind.unwrap_or("All"))).fg(HEADER_FG));
            }
        }
        if searching {
            info.push(
                Span::raw(format!(
                    "/{}{}   ",
                    self.search,
                    if editing { "_" } else { "" }
                ))
                .fg(MATCH_BG),
            );
            let count = self.rows.len();
            let unit = if count == 1 { "match" } else { "matches" };
            info.push(Span::raw(format!("{count} {unit}")).fg(MUTED));
        } else {
            let index = row.map_or(0, |_| self.selected + 1);
            info.push(Span::raw(format!("{index} / {}", self.rows.len())).fg(MUTED));
            if let Some(row) = row {
                info.push(Span::raw(format!("   ·   ID {}", row.object.id)).fg(MUTED));
            }
        }
        if let Some((_, id)) = self.filter {
            info.push(Span::raw("   "));
            info.push(Span::styled(format!(" Filter 0x{id:08X} "), match_style()));
        }
        frame.render_widget(Paragraph::new(Line::from(info)), summary);
        let side = if body.width >= 70 { 23 } else { 0 };
        let [sidebar, table] = split_horizontal(body, Values::Lengths([side, body.width - side]));
        if side > 0 {
            self.render_types(frame, sidebar);
        }
        if self.rows.is_empty() {
            let reason = if searching {
                Span::raw("No matches").fg(MUTED)
            } else if self.timeline.as_ref().is_some_and(|t| t.pending.is_some()) {
                Span::raw("Reading object history…").fg(MUTED)
            } else if self.timeline.as_ref().is_some_and(|t| t.rows.is_empty()) {
                Span::raw("No objects in this time range").fg(MUTED)
            } else if !self.exclusions.is_empty() {
                Span::raw("No visible objects · E to review exclusions").fg(EXCLUDED_FG)
            } else {
                Span::raw("Waiting for visible objects").fg(MUTED)
            };
            frame.render_widget(Paragraph::new(reason).centered(), table);
            return;
        }
        let wide = table.width >= 79;
        let multiple = self.sources.len() > 1 && table.width >= 101;
        let id_width = if self.rows.iter().any(|r| r.object.id > u32::MAX.into()) {
            18
        } else {
            10
        };
        let show_id = table.width >= id_width + 28;
        let mut widths = vec![Constraint::Length(2)];
        let mut titles = vec![""];
        if show_id {
            widths.push(Constraint::Length(id_width));
            titles.push("ID");
        }
        widths.extend([
            Constraint::Length(if table.width < 54 { 9 } else { 14 }),
            Constraint::Fill(1),
        ]);
        titles.extend(["Type", "Name"]);
        if wide {
            widths.push(Constraint::Length((table.width / 3).clamp(25, 45)));
            titles.push("Position (X, Y, Z)");
        }
        if multiple {
            widths.push(Constraint::Length(10));
            titles.push("Source");
        }
        let start = self
            .selected
            .saturating_sub(self.page / 2)
            .min(self.rows.len().saturating_sub(self.page));
        let rows =
            self.rows
                .iter()
                .enumerate()
                .skip(start)
                .take(self.page)
                .map(|(i, row)| {
                    let object = &row.object;
                    let pin = self.pins.iter().any(|pin| pin.key == row.key());
                    let active = self.selected == i;
                    let marker = Line::from(vec![
                        Span::raw(if active { "›" } else { " " }).white().bold(),
                        Span::raw(if pin { "◆" } else { " " }).fg(PIN_FG),
                    ]);
                    let mut cells = vec![Cell::from(marker)];
                    if show_id {
                        let id = Cell::from(format!("0x{:08X}", object.id));
                        cells.push(if self.filter == Some(row.key()) {
                            id.style(match_style())
                        } else {
                            id
                        });
                    }
                    cells.push(Cell::from(Span::styled(
                        object.kind,
                        object_style(object.kind, false),
                    )));
                    cells.push(Cell::from(if object.name.is_empty() {
                        "—"
                    } else {
                        &object.name
                    }));
                    if wide {
                        cells.push(object.position.map_or_else(
                            || Cell::from("—").fg(MUTED),
                            |p| Cell::from(position(p)),
                        ));
                    }
                    if multiple {
                        cells.push(Cell::from(row.label));
                    }
                    let row = Row::new(cells);
                    if active {
                        row.fg(Color::White).bg(SELECTED_BG).bold()
                    } else {
                        row.bg(stripe(i))
                    }
                });
        frame.render_widget(
            Table::new(rows, widths)
                .header(header(titles))
                .column_spacing(2),
            table,
        );
        scrollbar(
            frame,
            Rect::new(table.x, table.y + 1, table.width, table.height - 1),
            start,
            self.rows.len(),
        );
    }

    fn render_types(&self, frame: &mut Frame, sidebar: Rect) {
        let index = self
            .kinds
            .iter()
            .position(|(kind, _)| Some(*kind) == self.kind)
            .map_or(0, |i| i + 1);
        let offset = (index + 1).saturating_sub(self.page);
        let total = self.kinds.iter().map(|(_, n)| n).sum();
        let rows = std::iter::once(("All", total))
            .chain(self.kinds.iter().copied())
            .enumerate()
            .skip(offset)
            .take(self.page)
            .map(|(i, (kind, count))| {
                let active = index == i;
                let style = match (i, active) {
                    (0, true) => Style::new().fg(Color::White).bg(SELECTED_BG).bold(),
                    (0, false) => Style::new().fg(HEADER_FG).bg(ROW_BG),
                    _ => object_style(kind, active),
                };
                Row::new(vec![
                    Cell::from(if active { "›" } else { "" }),
                    Cell::from(kind),
                    Cell::from(Line::from(count.to_string()).right_aligned()),
                ])
                .style(style)
            });
        let divider = Block::new()
            .borders(Borders::RIGHT)
            .border_style(Style::new().fg(DIVIDER));
        frame.render_widget(
            divider,
            Rect {
                width: sidebar.width - 1,
                ..sidebar
            },
        );
        let types = Table::new(
            rows,
            [
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(5),
            ],
        )
        .header(header(vec!["", "Type", "Count"]));
        frame.render_widget(
            types,
            Rect {
                width: sidebar.width - 3,
                ..sidebar
            },
        );
    }

    fn render_observer(
        &mut self,
        frame: &mut Frame,
        summary: Rect,
        body: Rect,
        settings: &Settings,
    ) {
        let pin_count = self.pins.len();
        let Some(pin) = self.pins.get_mut(self.current) else {
            frame.render_widget(
                Paragraph::new(if self.paused.is_empty() {
                    Span::raw("Pin an object in Object Viewer with Space").fg(HEADER_FG)
                } else {
                    Span::raw("Pins paused · E to review exclusions").fg(EXCLUDED_FG)
                })
                .wrap(Wrap { trim: true })
                .centered(),
                body,
            );
            return;
        };
        self.page = body.height.saturating_sub(3) as usize;
        let active = self.filter == Some(pin.key);
        let (label, id) = pin.key;
        let mut info = vec![
            Span::raw(format!(" ‹ {}/{} ›  ", self.current + 1, pin_count))
                .fg(PIN_FG)
                .bold(),
            Span::styled(format!(" {} ", pin.kind), object_style(&pin.kind, true)),
            if pin.name.is_empty() {
                Span::default()
            } else {
                Span::raw(format!(" {} ", pin.name))
                    .fg(PANEL_BG)
                    .bg(HEADER_FG)
                    .bold()
            },
            Span::raw("  "),
            if self.timeline.is_some() && pin.visible {
                Span::raw("At range end").fg(PIN_FG)
            } else if pin.visible {
                Span::raw("● Live").light_green()
            } else {
                Span::raw("○ Out of view").fg(MUTED)
            },
            Span::raw("   "),
        ];
        let identity = format!(" 0x{id:08X} ");
        info.push(if active {
            Span::styled(format!(" Filter{identity}"), match_style())
        } else {
            Span::raw(identity).fg(HEADER_FG)
        });
        info.push(Span::raw(format!(" · {id} · {label}")).fg(MUTED));
        frame.render_widget(Paragraph::new(Line::from(info)), summary);

        let split = body.width >= 70;
        if split {
            [self.fields_area, self.history_area] =
                Layout::horizontal([Constraint::Percentage(44), Constraint::Percentage(56)])
                    .spacing(1)
                    .areas(body);
        } else {
            self.fields_area = body;
            self.history_area = body;
        }
        self.field_scroll = self.field_scroll.min(pin.fields.len().saturating_sub(1));
        // Each card has two borders and two cells of padding.
        let (state_width, value_width) = column_widths(
            self.fields_area.width.saturating_sub(4 + 3),
            pin.fields.iter().map(|f| (cells(&f.path), cells(&f.value))),
        );
        let state_lines = self.field_rows.measure(pin.fields.iter().map(|field| {
            path_height(&field.path, state_width).max(value_height(&field.value, value_width))
        }));
        let history_inner = self.history_area.width.saturating_sub(4);
        let time_width = match history_inner {
            0..=29 => 0,
            30..=63 => 8,
            _ => 12,
        };
        let (event_width, change_width) = column_widths(
            history_inner.saturating_sub(time_width + 4),
            pin.rows().map(|(c, nested)| {
                let key = if c.children.is_empty() {
                    (cells(&c.path) + 2 * usize::from(nested)).max(c.action.len())
                } else {
                    13
                };
                (key, cells(&c.text))
            }),
        );
        let history_lines = self.history_rows.measure(pin.rows().map(|(c, nested)| {
            let key = if c.path.is_empty() { c.action } else { &c.path };
            path_height(key, event_width - 2 * usize::from(nested))
                .max(value_height(&c.text, change_width))
        }));
        let total = self.history_rows.offsets.len() - 1;
        pin.history_scroll = pin.history_scroll.min(total.saturating_sub(1));
        if self.pane == Pane::Auto {
            self.pane = if state_lines > self.page && history_lines <= self.page {
                Pane::State
            } else {
                Pane::History
            };
        }
        let fields_active = self.pane == Pane::State;
        if !split {
            if fields_active {
                self.history_area = Rect::default();
            } else {
                self.fields_area = Rect::default();
            }
        }
        let filter = pin.field_filter.as_deref();
        let long_filter = filter.filter(|path| cells(path) + 31 > self.history_area.width as usize);
        let clipped = if fields_active {
            pin.fields
                .get(self.field_scroll)
                .filter(|f| cells(&f.path) > state_width)
                .map(|f| f.path.as_str())
        } else {
            pin.rows()
                .nth(pin.history_scroll)
                .filter(|(c, nested)| cells(&c.path) + 2 * usize::from(*nested) > event_width)
                .map(|(c, _)| c.path.as_str())
        }
        .or(long_filter);
        if let Some(path) = clipped {
            let text = Paragraph::new(path).fg(PIN_FG).wrap(Wrap { trim: false });
            let spare = summary.height - 1;
            let height = text
                .line_count(summary.width)
                .min(usize::from(spare + body.height - 4)) as u16;
            let extra = height.saturating_sub(spare);
            for area in [&mut self.fields_area, &mut self.history_area] {
                if area.width > 0 {
                    area.y += extra;
                    area.height -= extra;
                }
            }
            self.page -= usize::from(extra);
            frame.render_widget(
                text,
                Rect::new(summary.x, summary.y + 1, summary.width, height),
            );
        }
        if self.fields_area.width > 0 {
            self.field_rows.layout(self.field_scroll, self.page);
            let title = if pin.visible {
                "Current state"
            } else {
                "Last known state"
            };
            let area = card(
                frame,
                self.fields_area,
                title,
                fields_active,
                &self.field_rows,
            );
            let width = state_width;
            let (rows, values): (Vec<_>, Vec<_>) = pin
                .fields
                .iter()
                .enumerate()
                .skip(self.field_rows.visible.start)
                .take(self.field_rows.visible.len())
                .map(|(i, field)| {
                    let change = field
                        .changed
                        .filter(|_| pin.visible)
                        .and_then(|t| highlight(t.elapsed(), settings));
                    // Use the existing gap so toggling markers never reflows a field.
                    let marker = if change.is_some() && settings.object_observer.change_markers {
                        "*"
                    } else {
                        ""
                    };
                    let row = Row::new([
                        field_cell(&field.path, width, 0).fg(MUTED),
                        Cell::from(marker).fg(MATCH_BG).bold(),
                    ])
                    .height(self.field_rows.height(i))
                    .bg(if fields_active && i == self.field_scroll {
                        SELECTED_BG
                    } else {
                        stripe(i)
                    });
                    let style = change.unwrap_or_else(|| Style::new().fg(Color::White).bold());
                    (row, Paragraph::new(field.value.as_str()).style(style))
                })
                .unzip();
            frame.render_widget(
                Table::new(
                    rows,
                    [
                        Constraint::Length(width as u16),
                        Constraint::Length(1),
                        Constraint::Fill(1),
                    ],
                )
                .header(header(vec!["Field", "", "Value"]))
                .column_spacing(1),
                area,
            );
            self.field_rows
                .render_values(frame, area, value_width, values);
            if fields_active && settings.general.additional_markers {
                self.field_rows.mark(frame, area, self.field_scroll);
            }
        }
        if self.history_area.width > 0 {
            self.history_rows.layout(pin.history_scroll, self.page);
            let title = if long_filter.is_some() {
                "History · filtered".to_string()
            } else if let Some(path) = filter {
                format!("History · {path}")
            } else if pin.show_events {
                "Events".to_string()
            } else {
                "History".to_string()
            };
            let area = card(
                frame,
                self.history_area,
                &title,
                !fields_active,
                &self.history_rows,
            );
            if total == 0 {
                let message =
                    if self.timeline.is_some() && pin.show_events && !pin.history.is_empty() {
                        "No events in range · H for field changes"
                    } else if self.timeline.is_some() {
                        "No matching changes in this time range"
                    } else if pin.field_filter.is_some() {
                        "Waiting for field changes…"
                    } else if pin.visible {
                        "Waiting for activity…"
                    } else {
                        "Waiting for object…"
                    };
                frame.render_widget(Paragraph::new(message).fg(MUTED), area);
                return;
            }
            let width = event_width;
            let (rows, values): (Vec<_>, Vec<_>) = pin
                .rows()
                .enumerate()
                .skip(self.history_rows.visible.start)
                .take(self.history_rows.visible.len())
                .map(|(i, (change, nested))| {
                    let color = match change.action {
                        "Removed" | "Gap" => Color::LightRed,
                        "Changed" => Color::Rgb(133, 201, 255),
                        _ => activity_color(change.transition),
                    };
                    let action = if !change.children.is_empty() {
                        let icon = if change.expanded { "▾" } else { "▸" };
                        let count = change.children.len();
                        let label = format!("{icon} {count} changes");
                        Cell::from(if cells(&label) <= width {
                            label
                        } else {
                            format!("{icon} ×{count}")
                        })
                    } else {
                        let key = if change.path.is_empty() {
                            change.action
                        } else {
                            &change.path
                        };
                        field_cell(key, width, 2 * usize::from(nested))
                    };
                    let value = match change.text.split_once(" → ") {
                        Some((old, new)) if !change.text.contains('\n') => {
                            Paragraph::new(Line::from(vec![
                                Span::raw(old).fg(MUTED),
                                Span::raw(" → ").fg(PIN_FG),
                                Span::raw(new).white().bold(),
                            ]))
                        }
                        _ => Paragraph::new(change.text.as_str()),
                    };
                    let row = Row::new([
                        Cell::from(if nested { "" } else { change.time.as_str() }).fg(MUTED),
                        action.fg(color),
                    ])
                    .height(self.history_rows.height(i))
                    .bg(if !fields_active && i == pin.history_scroll {
                        SELECTED_BG
                    } else {
                        stripe(i)
                    });
                    (row, value)
                })
                .unzip();
            frame.render_widget(
                Table::new(
                    rows,
                    [
                        Constraint::Length(time_width),
                        Constraint::Length(width as u16),
                        Constraint::Fill(1),
                    ],
                )
                .header(header(vec!["Time", "Event", "Change"]))
                .column_spacing(2),
                area,
            );
            self.history_rows
                .render_values(frame, area, change_width, values);
            if !fields_active && settings.general.additional_markers {
                self.history_rows.mark(frame, area, pin.history_scroll);
            }
        }
    }
}

fn card(frame: &mut Frame, rect: Rect, title: &str, active: bool, rows: &ObserverRows) -> Rect {
    let start = rows.visible.start;
    let end = rows.visible.end;
    let total = rows.offsets.len() - 1;
    let status = if total > rows.visible.len() {
        format!(" {}–{end}/{total} ", start + 1)
    } else {
        format!(" {total} ")
    };
    let accent = if active { PIN_FG } else { DIVIDER };
    let title = if active {
        Span::raw(format!(" › {title} "))
            .fg(PANEL_BG)
            .bg(accent)
            .bold()
    } else {
        Span::raw(format!(" {title} ")).fg(HEADER_FG).bold()
    };
    let block = Block::bordered()
        .border_set(border::ROUNDED)
        .border_style(Style::new().fg(accent))
        .title(title)
        .title(Line::from(status).right_aligned().fg(MUTED));
    let area = block.inner(rect);
    frame.render_widget(block, rect);
    scrollbar(
        frame,
        Rect::new(rect.x, rect.y + 2, rect.width, rect.height - 3),
        rows.offsets[start] + rows.crop(),
        rows.offsets[total],
    );
    area.inner(Margin {
        horizontal: 1,
        vertical: 0,
    })
}
