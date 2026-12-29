use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Cell, Paragraph, Wrap};

const WRAP: Wrap = Wrap { trim: false };

pub(super) fn cells(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        Span::raw(text).width()
    }
}

pub(super) fn column_widths(
    available: u16,
    widths: impl Iterator<Item = (usize, usize)>,
) -> (usize, u16) {
    let (keys, values) = widths.fold((8, 8), |(k, v), (key, value)| (k.max(key), v.max(value)));
    let available = usize::from(available);
    // Let short values yield space to paths, while keeping long values readable.
    let reserve = values.min((available / 3).max(8));
    let field = keys.min(available.saturating_sub(reserve));
    (field, (available - field) as u16)
}

pub(super) fn value_height(value: &str, width: u16) -> usize {
    if cells(value) <= usize::from(width) && !value.contains('\n') {
        return 1;
    }
    Paragraph::new(value).wrap(WRAP).line_count(width).max(1)
}

// Keep logical rows for selection and filtering, and count terminal lines for paging.
#[derive(Default)]
pub(super) struct ObserverRows {
    pub(super) offsets: Vec<usize>,
    pub(super) visible: std::ops::Range<usize>,
    pub(super) crop: usize,
    cursor: usize,
    page: usize,
}

impl ObserverRows {
    pub(super) fn measure(&mut self, heights: impl Iterator<Item = usize>) -> usize {
        self.offsets.clear();
        self.offsets.push(0);
        let mut lines = 0;
        for height in heights {
            lines += height.max(1);
            self.offsets.push(lines);
        }
        lines
    }

    pub(super) fn layout(&mut self, cursor: usize, page: usize) {
        let lines = self.offsets.last().copied().unwrap_or_default();
        let last = self
            .offsets
            .partition_point(|&offset| offset < lines.saturating_sub(page));
        let start = cursor.min(last);
        let end = self
            .offsets
            .partition_point(|&offset| offset <= self.offsets[start] + page)
            - 1;
        // A single value can be taller than the pane. Keep its field name
        // in place while the value scrolls, then resume normal row navigation.
        let end = end.max(start + 1).min(self.offsets.len() - 1);
        if self.cursor != cursor {
            self.crop = 0;
        }
        self.cursor = cursor;
        self.page = page;
        self.visible = start..end;
    }

    // A taller window can fit the whole value. Keep the requested offset
    // for when the original pane is restored.
    pub(super) fn crop(&self) -> usize {
        let height = self.offsets[self.visible.end] - self.offsets[self.visible.start];
        self.crop.min(height.saturating_sub(self.page))
    }

    pub(super) fn height(&self, i: usize) -> u16 {
        (self.offsets[i + 1] - self.offsets[i]).min(self.page) as u16
    }

    pub(super) fn mark(&self, frame: &mut Frame, area: Rect, cursor: usize) {
        if self.visible.contains(&cursor) {
            let row = self.offsets[cursor] - self.offsets[self.visible.start];
            frame.render_widget(
                Span::raw("❯"),
                Rect::new(area.x - 1, area.y + 1 + row as u16, 1, 1),
            );
        }
    }

    // Table cells clip long lines. Use the same paragraph wrapping here and
    // in value_height so the value, row background and mouse hit area agree.
    pub(super) fn render_values(
        &self,
        frame: &mut Frame,
        area: Rect,
        width: u16,
        values: Vec<Paragraph<'_>>,
    ) {
        let mut y = area.y + 1;
        for (i, value) in self.visible.clone().zip(values) {
            let rect = Rect::new(area.right() - width, y, width, self.height(i));
            frame.render_widget(value.wrap(WRAP).scroll((self.crop() as u16, 0)), rect);
            y += rect.height;
        }
    }

    pub(super) fn at_line(&self, line: usize) -> Option<usize> {
        if line >= self.page {
            return None;
        }
        let offset = self.offsets.get(self.visible.start)? + self.crop() + line;
        let row = self.offsets.partition_point(|&start| start <= offset) - 1;
        self.visible.contains(&row).then_some(row)
    }

    pub(super) fn step(&mut self, cursor: usize, step: usize, key: KeyCode) -> usize {
        if key == KeyCode::Home {
            self.crop = 0;
        }
        let Some(&offset) = self.offsets.get(cursor) else {
            return step;
        };
        if cursor == self.visible.start
            && let Some(&next) = self.offsets.get(cursor + 1)
        {
            let overflow = (next - offset)
                .saturating_sub(self.page)
                .min(u16::MAX as usize);
            self.crop = self.crop.min(overflow);
            match key {
                KeyCode::Down | KeyCode::PageDown if self.crop < overflow => {
                    self.crop = (self.crop + step).min(overflow);
                    return 0;
                }
                KeyCode::Up | KeyCode::PageUp if self.crop > 0 => {
                    self.crop = self.crop.saturating_sub(step);
                    return 0;
                }
                KeyCode::End => self.crop = overflow,
                _ => {}
            }
        }
        match key {
            KeyCode::PageUp => {
                cursor
                    - self
                        .offsets
                        .partition_point(|&n| n < offset.saturating_sub(step))
            }
            KeyCode::PageDown => self.offsets.partition_point(|&n| n <= offset + step) - 1 - cursor,
            _ => step,
        }
        .max(1)
    }
}

fn path_lines(mut path: &str, width: usize) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if path.is_empty() {
            return None;
        }
        let mut remaining = width;
        let mut boundary = 0;
        for (i, ch) in path.char_indices() {
            let Some(rest) = remaining.checked_sub(cells(ch.encode_utf8(&mut [0; 4]))) else {
                let end = if boundary > 0 {
                    boundary
                } else if i == 0 {
                    ch.len_utf8()
                } else {
                    i
                };
                let (line, tail) = path.split_at(end);
                path = tail;
                return Some(line);
            };
            remaining = rest;
            if matches!(ch, '.' | '_') && remaining <= width / 2 {
                boundary = i + 1;
            }
        }
        Some(std::mem::take(&mut path))
    })
}

pub(super) fn path_height(path: &str, width: usize) -> usize {
    if cells(path) <= width {
        1
    } else {
        path_lines(path, width).count()
    }
}

pub(super) fn field_cell(path: &str, width: usize, indent: usize) -> Cell<'_> {
    if indent == 0 && cells(path) <= width {
        return Cell::from(path);
    }
    let lines = path_lines(path, width - indent).map(|part| {
        if indent == 0 {
            Line::raw(part)
        } else {
            Line::from(vec![Span::raw("  "), Span::raw(part)])
        }
    });
    Cell::from(Text::from(lines.collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_retains_path_segments_array_indexes_and_wide_characters() {
        for path in [
            "modifiers.max_defense_chance_increase",
            "unit.PowerRegenInterruptedFlatModifier[0]",
            "stats.сопротивление[0].火焰",
        ] {
            for width in 8..=48 {
                let lines: Vec<_> = path_lines(path, width).collect();
                assert_eq!(lines.len(), path_height(path, width));
                assert!(lines.iter().all(|line| cells(line) <= width));
                assert_eq!(lines.concat(), path);
            }
        }
    }
}
