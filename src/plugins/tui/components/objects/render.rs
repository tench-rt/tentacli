use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::prelude::{Color, Line, Span, Style, Stylize};
use ratatui::symbols::border;
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Paragraph, Row, Scrollbar, ScrollbarState, Table,
};
use std::time::Duration;

use super::{Objects, Pane};
use crate::plugins::tui::components::filter_hint;
use crate::plugins::tui::layout::{Values, split_horizontal, split_vertical};
use crate::plugins::tui::theme::{
    ALT_ROW_BG, DIVIDER, EXCLUDED_FG, FOCUS_BG, HEADER_BG, HEADER_FG, MATCH_BG, MUTED, PANEL_BG,
    PIN_FG, ROW_BG, SELECTED_BG, activity_color, excluded_style, match_style, object_style,
};
use crate::plugins::tui::traits::UIComponent;

fn tab(label: &'static str, active: bool) -> Span<'static> {
    if active {
        Span::raw(label).fg(PANEL_BG).bg(FOCUS_BG).bold()
    } else {
        Span::raw(label).fg(HEADER_FG).bg(HEADER_BG)
    }
}

fn instructions(keys: &[(&str, &str)], width: u16) -> Line<'static> {
    let mut line = Line::default();
    for &(key, action) in keys {
        if action.is_empty() {
            continue;
        }
        let part = Line::from(vec![
            Span::raw(format!(" {key} "))
                .fg(HEADER_FG)
                .bg(HEADER_BG)
                .bold(),
            Span::raw(format!(" {action}  ")).fg(HEADER_FG),
        ]);
        if line.width() + part.width() > width as usize {
            continue;
        }
        line.spans.extend(part.spans);
    }
    line.centered()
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

fn heat(age: Duration) -> Color {
    let t = (age.as_secs_f32() / 3.0).min(1.0);
    Color::Rgb(255, (126.0 + 129.0 * t) as u8, (52.0 + 203.0 * t) as u8)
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

fn field_path(path: &str, width: usize) -> String {
    match path.char_indices().rev().nth(width.saturating_sub(2)) {
        Some((index, _)) if index > 1 => format!("…{}", &path[index..]),
        _ => path.to_owned(),
    }
}

impl UIComponent for Objects {
    fn render(&mut self, frame: &mut Frame, rect: Rect) {
        if !self.opened {
            return;
        }
        self.fields_area = Rect::default();
        self.history_area = Rect::default();
        frame.render_widget(Clear, rect);
        let block = Block::bordered()
            .border_set(border::ROUNDED)
            .style(Style::new().fg(HEADER_FG).bg(PANEL_BG))
            .border_style(Style::new().fg(DIVIDER));
        let area = block.inner(rect);
        frame.render_widget(block, rect);
        if area.width < 40 || area.height < 8 {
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
        self.render_tabs(frame, tabs);
        let footer = Rect::new(footer.x, footer.y + gap, footer.width, 1);
        if self.show_excluded {
            self.render_excluded(frame, summary, body, footer);
        } else if self.observing {
            self.render_observer(frame, summary, body, footer);
        } else {
            self.render_viewer(frame, summary, body, footer);
        }
    }
}

impl Objects {
    fn render_tabs(&self, frame: &mut Frame, area: Rect) {
        let short = area.width < 55;
        let excluded = self.show_excluded;
        let count = self.exclusions.len();
        let badge = if count > 0 {
            excluded_style(!excluded)
        } else {
            Style::new().fg(MUTED).bg(ROW_BG).bold()
        };
        let tabs = Line::from(vec![
            tab(
                if short { " Viewer " } else { " Object Viewer " },
                !self.observing && !excluded,
            ),
            Span::raw(" "),
            tab(
                if short {
                    " Observer "
                } else {
                    " Object Observer "
                },
                self.observing && !excluded,
            ),
            Span::raw(format!(" {} ", self.pins.len()))
                .fg(PANEL_BG)
                .bg(PIN_FG)
                .bold(),
            Span::raw(" "),
            Span::styled(" E ", badge),
            if count > 0 {
                Span::styled(" Excluded ", excluded_style(excluded))
            } else {
                tab(" Excluded ", excluded)
            },
            Span::styled(format!(" {count} "), badge),
        ]);
        frame.render_widget(Paragraph::new(tabs).centered().bg(ROW_BG), area);
    }

    fn render_excluded(&mut self, frame: &mut Frame, summary: Rect, body: Rect, footer: Rect) {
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
            frame.render_widget(instructions(&[("Esc", "Back")], footer.width), footer);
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
        frame.render_widget(
            instructions(
                &[
                    ("Enter", "Restore"),
                    ("Esc", "Back"),
                    ("C", "Restore all"),
                    ("↑↓", "Select"),
                ],
                footer.width,
            ),
            footer,
        );
    }

    fn render_viewer(&mut self, frame: &mut Frame, summary: Rect, body: Rect, footer: Rect) {
        self.fields_area = body;
        self.page = body.height.saturating_sub(1) as usize;
        let row = self.rows.get(self.selected);
        let pin_action = match row {
            Some(row) if self.pins.iter().any(|pin| pin.key == row.key()) => "Unpin",
            Some(_) => "Pin",
            None => "",
        };
        let mut info = vec![
            Span::raw(format!(" ◆ {} pinned ", self.pins.len()))
                .fg(PIN_FG)
                .bold(),
            Span::raw(format!("  {}   ", self.kind.unwrap_or("All types")))
                .fg(HEADER_FG)
                .bold(),
        ];
        let searching = self.searching || !self.search.is_empty();
        if searching {
            info.push(
                Span::raw(format!(
                    "/{}{}   ",
                    self.search,
                    if self.searching { "_" } else { "" }
                ))
                .fg(MATCH_BG),
            );
            info.push(Span::raw(format!("{} matches", self.rows.len())).fg(MUTED));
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
        let active = row.is_some_and(|row| self.filter == Some(row.key()));
        let reset = (self.filter.is_some() && !active) || searching || self.kind.is_some();
        let keys: &[(&str, &str)] = if self.searching {
            &[
                ("Enter", "Apply"),
                ("Esc", "Clear search"),
                ("/", "Name or ID"),
            ]
        } else {
            &[
                ("Tab", "Observer"),
                ("F", row.map_or("", |_| filter_hint(active))),
                ("X", if row.is_some() { "Exclude" } else { "" }),
                ("Shift+X", if row.is_some() { "Exclude type" } else { "" }),
                ("Enter", if row.is_some() { "View" } else { "" }),
                ("Space", pin_action),
                ("C", if reset { "Reset filters" } else { "" }),
                ("←→", "Type"),
                ("/", "Find"),
                ("Esc", "Close"),
            ]
        };
        frame.render_widget(instructions(keys, footer.width), footer);

        let side = if body.width >= 70 { 23 } else { 0 };
        let [sidebar, table] = split_horizontal(body, Values::Lengths([side, body.width - side]));
        if side > 0 {
            self.render_types(frame, sidebar);
        }
        if self.rows.is_empty() {
            let reason = if searching {
                Span::raw("No matches").fg(MUTED)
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
        let mut widths = vec![
            Constraint::Length(2),
            Constraint::Length(id_width),
            Constraint::Length(if table.width < 54 { 9 } else { 14 }),
            Constraint::Fill(1),
        ];
        let mut titles = vec!["", "ID", "Type", "Name"];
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
                    let id = Cell::from(format!("0x{:08X}", object.id));
                    let mut cells = vec![
                        Cell::from(marker),
                        if self.filter == Some(row.key()) {
                            id.style(match_style())
                        } else {
                            id
                        },
                        Cell::from(Span::styled(object.kind, object_style(object.kind, false))),
                        Cell::from(if object.name.is_empty() {
                            "—"
                        } else {
                            &object.name
                        }),
                    ];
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

    fn render_observer(&mut self, frame: &mut Frame, summary: Rect, body: Rect, footer: Rect) {
        let pin_count = self.pins.len();
        let Some(pin) = self.pins.get_mut(self.current) else {
            frame.render_widget(
                Paragraph::new(if self.paused.is_empty() {
                    Span::raw("Pin an object in Object Viewer with Space").fg(HEADER_FG)
                } else {
                    Span::raw("Pins paused · E to review exclusions").fg(EXCLUDED_FG)
                })
                .centered(),
                body,
            );
            frame.render_widget(
                instructions(&[("Tab", "Viewer"), ("Esc", "Close")], footer.width),
                footer,
            );
            return;
        };
        self.page = body.height.saturating_sub(3) as usize;
        if self.pane == Pane::Auto {
            self.pane = if pin.fields.len() > self.page && pin.entries().len() <= self.page {
                Pane::State
            } else {
                Pane::History
            };
        }
        let fields_active = self.pane == Pane::State;
        let active = self.filter == Some(pin.key);
        let keys = [
            ("Tab", "Viewer"),
            ("H", pin.history_hint()),
            ("F", filter_hint(active)),
            (
                "Enter",
                if fields_active {
                    "Focus history"
                } else {
                    "Focus state"
                },
            ),
            (
                "↑↓",
                if fields_active {
                    "Scroll state"
                } else {
                    "Scroll history"
                },
            ),
            ("Space", "Unpin"),
            ("X", "Exclude"),
            ("Shift+X", "Exclude type"),
            ("←→", "Pins"),
            (
                "C",
                if self.filter.is_some() && !active {
                    "Reset filter"
                } else {
                    ""
                },
            ),
            ("PgUp/Dn", "Page"),
            ("Home", "Top"),
            ("Esc", "Close"),
        ];
        frame.render_widget(instructions(&keys, footer.width), footer);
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
            if pin.visible {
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

        if body.width >= 70 {
            [self.fields_area, self.history_area] =
                Layout::horizontal([Constraint::Percentage(44), Constraint::Percentage(56)])
                    .spacing(1)
                    .areas(body);
        } else if fields_active {
            self.fields_area = body;
        } else {
            self.history_area = body;
        }
        self.field_scroll = self
            .field_scroll
            .min(pin.fields.len().saturating_sub(self.page));
        pin.history_scroll = pin
            .history_scroll
            .min(pin.entries().len().saturating_sub(self.page));

        if self.fields_area.width > 0 {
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
                self.field_scroll,
                pin.fields.len(),
            );
            let keys = pin.fields.iter().map(|f| f.path.len()).max().unwrap_or(0);
            let width = keys.clamp(8, (area.width as usize * 2 / 5).max(8));
            let rows = pin
                .fields
                .iter()
                .enumerate()
                .skip(self.field_scroll)
                .take(self.page)
                .map(|(i, field)| {
                    let color = field
                        .changed
                        .filter(|_| pin.visible)
                        .map_or(Color::White, |t| heat(t.elapsed()));
                    Row::new(vec![
                        Cell::from(field_path(&field.path, width)).fg(MUTED),
                        Cell::from(field.value.as_str()).fg(color).bold(),
                    ])
                    .bg(stripe(i))
                });
            frame.render_widget(
                Table::new(
                    rows,
                    [Constraint::Length(width as u16), Constraint::Fill(1)],
                )
                .header(header(vec!["Field", "Value"]))
                .column_spacing(3),
                area,
            );
        }
        if self.history_area.width > 0 {
            let area = card(
                frame,
                self.history_area,
                if pin.show_events { "Events" } else { "History" },
                !fields_active,
                pin.history_scroll,
                pin.entries().len(),
            );
            let entries = pin.entries();
            if pin.show_events && entries.is_empty() {
                let message = if pin.visible {
                    "Waiting for activity…"
                } else {
                    "Waiting for object…"
                };
                frame.render_widget(Paragraph::new(message).fg(MUTED), area);
                return;
            }
            let keys = entries
                .iter()
                .map(|c| c.path.len().max(c.action.len()))
                .max()
                .unwrap_or(0);
            let width = keys.clamp(9, (area.width as usize / 3).max(9));
            let rows = entries
                .iter()
                .enumerate()
                .skip(pin.history_scroll)
                .take(self.page)
                .map(|(i, change)| {
                    let color = match change.action {
                        "Removed" | "Gap" => Color::LightRed,
                        "Changed" => Color::Rgb(133, 201, 255),
                        _ => activity_color(change.transition),
                    };
                    let action = if change.path.is_empty() {
                        change.action.to_string()
                    } else {
                        field_path(&change.path, width)
                    };
                    let value = match change.text.split_once(" → ") {
                        Some((old, new)) => Line::from(vec![
                            Span::raw(old).fg(MUTED),
                            Span::raw(" → ").fg(PIN_FG),
                            Span::raw(new).white().bold(),
                        ]),
                        None => Line::from(change.text.as_str()),
                    };
                    Row::new(vec![
                        Cell::from(change.time.as_str()).fg(MUTED),
                        Cell::from(action).fg(color),
                        Cell::from(value),
                    ])
                    .bg(stripe(i))
                });
            frame.render_widget(
                Table::new(
                    rows,
                    [
                        Constraint::Length(if area.width >= 64 { 12 } else { 8 }),
                        Constraint::Length(width as u16),
                        Constraint::Fill(1),
                    ],
                )
                .header(header(vec!["Time", "Event", "Change"]))
                .column_spacing(2),
                area,
            );
        }
    }
}

fn card(
    frame: &mut Frame,
    rect: Rect,
    title: &str,
    active: bool,
    start: usize,
    total: usize,
) -> Rect {
    let count = rect.height.saturating_sub(3) as usize;
    let end = (start + count).min(total);
    let status = if total > count {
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
        start,
        total,
    );
    area.inner(Margin {
        horizontal: 1,
        vertical: 0,
    })
}
