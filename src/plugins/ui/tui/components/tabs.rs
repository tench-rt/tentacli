//! A single scrollable strip. Offsets and visibility are measured in terminal cells.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::prelude::{Color, Line, Span, Stylize};

use crate::plugins::ui::tui::theme::{HEADER_FG, PANEL_BG, ROW_BG};

#[derive(Default)]
pub struct Tabs {
    offset: usize,
}

impl Tabs {
    pub fn render(&mut self, frame: &mut Frame, area: Rect, tabs: &[(&str, Color)], active: usize) {
        let Some(&(label, accent)) = tabs.get(active) else {
            return;
        };
        if area.is_empty() {
            return;
        }

        let mut line = Line::default();
        let mut selected = 0..0;
        for (i, &(name, color)) in tabs.iter().enumerate() {
            if i > 0 {
                line.push_span(" ");
            }
            if i == active {
                let start = line.width();
                line.push_span(Span::raw(format!("[{name}]")).fg(PANEL_BG).bg(color).bold());
                selected = start..line.width();
            } else {
                line.push_span(Span::raw(format!(" {name} ")).fg(HEADER_FG).bg(ROW_BG));
            }
        }

        let width = usize::from(area.width);
        let total = line.width();
        if total <= width {
            self.offset = 0;
            frame.render_widget(line, area);
            return;
        }

        // If space is tight, drop the brackets and all neighbours before
        // clipping a label. A terminal may even be narrower than both arrows.
        if selected.len() + 2 > width {
            let left = active > 0 && width > 1;
            let right = active + 1 < tabs.len() && width > 1 + usize::from(left);
            let room = width - usize::from(left) - usize::from(right);
            let label = Span::raw(label).fg(PANEL_BG).bg(accent).bold();
            let x = area.x + u16::from(left);
            let cell = Rect::new(x, area.y, room as u16, 1);
            if label.width() <= room {
                frame.render_widget(Line::from(label).centered(), cell);
            } else {
                frame.render_widget(label, cell);
                frame.render_widget(
                    Span::raw("…").fg(PANEL_BG).bg(accent),
                    Rect::new(cell.right() - 1, area.y, 1, 1),
                );
            }
            Self::arrows(frame, area, left, right);
            return;
        }

        // Reserve stable gutters so arrows appearing or disappearing never
        // move a label that is still in the middle third.
        let visible = width - 2;
        let last = total - visible;
        self.offset = self.offset.min(last);
        let center = selected.start + selected.len() / 2;
        let middle = self.offset + visible / 3..=self.offset + 2 * visible / 3;
        if !middle.contains(&center)
            || selected.start < self.offset
            || selected.end > self.offset + visible
        {
            self.offset = center.saturating_sub(visible / 2).min(last);
        }
        // Never show a stray suffix of the previous tab next to the arrow.
        let mut start = 0;
        for span in line.spans {
            let end = start + span.width();
            if start >= self.offset && end <= self.offset + visible {
                let x = area.x + 1 + (start - self.offset) as u16;
                frame.render_widget(span, Rect::new(x, area.y, (end - start) as u16, 1));
            }
            start = end;
        }
        Self::arrows(frame, area, self.offset > 0, self.offset < last);
    }

    fn arrows(frame: &mut Frame, area: Rect, left: bool, right: bool) {
        if left {
            frame.render_widget(Span::raw("‹").fg(HEADER_FG).bold(), area);
        }
        if right {
            let end = Rect::new(area.right() - 1, area.y, 1, 1);
            frame.render_widget(Span::raw("›").fg(HEADER_FG).bold(), end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn strip(tabs: &mut Tabs, width: u16, names: &[&str], active: usize) -> String {
        let labels: Vec<_> = names.iter().map(|&name| (name, HEADER_FG)).collect();
        let mut term = Terminal::new(TestBackend::new(width, 1)).unwrap();
        let frame = term
            .draw(|frame| tabs.render(frame, frame.area(), &labels, active))
            .unwrap();
        // TestBackend stores a padding cell after a wide glyph. Real terminals
        // advance by the glyph width and do not print that extra space.
        let mut line = String::new();
        let mut x = 0;
        while x < usize::from(width) {
            let symbol = frame.buffer.content[x].symbol();
            line.push_str(symbol);
            x += Span::raw(symbol).width().max(1);
        }
        line
    }

    #[test]
    fn settings_tabs_center_offscreen_items_and_stay_put_in_the_middle_third() {
        let names = [
            "General",
            "HEX",
            "Object Observer",
            "A",
            "B",
            "C",
            "D",
            "E",
            "Layout",
            "Diagnostics",
        ];
        let mut tabs = Tabs::default();
        let first = strip(&mut tabs, 32, &names, 0);
        assert!(
            first.contains("[General]") && !first.starts_with('‹') && first.ends_with('›'),
            "{first}"
        );
        let middle = strip(&mut tabs, 32, &names, 3);
        assert!(middle.starts_with('‹') && middle.ends_with('›'), "{middle}");
        assert_eq!(middle.chars().position(|c| c == 'A'), Some(16));
        let offset = tabs.offset;
        strip(&mut tabs, 32, &names, 4);
        assert_eq!(tabs.offset, offset);
        strip(&mut tabs, 32, &names, 5);
        assert!(tabs.offset > offset);
        let last = strip(&mut tabs, 32, &names, 9);
        assert!(
            last.contains("[Diagnostics]") && last.starts_with('‹') && !last.ends_with('›'),
            "{last}"
        );
        let wide = strip(&mut tabs, 120, &names, 9);
        assert!(!wide.contains(['‹', '›']));
        assert_eq!(tabs.offset, 0);
    }

    #[test]
    fn settings_tabs_keep_long_and_wide_labels_visible_on_resize() {
        let names = [
            "General",
            "Object Observer",
            "長い設定名",
            "Very long diagnostics and accessibility preferences",
            "HEX",
        ];
        let mut tabs = Tabs::default();
        for width in (1..=90).chain((1..=90).rev()) {
            for (active, name) in names.iter().enumerate() {
                let line = strip(&mut tabs, width, &names, active);
                let gutters = usize::from(active > 0) + usize::from(active + 1 < names.len());
                if Span::raw(*name).width() + gutters <= usize::from(width) {
                    assert!(line.contains(name), "width={width} name={name} line={line}");
                }
            }
        }
        let tiny = strip(&mut tabs, 9, &names, 1);
        assert!(tiny.starts_with('‹') && tiny.ends_with('›'), "{tiny}");
    }
}
