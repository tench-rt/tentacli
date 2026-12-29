use ratatui::layout::{Constraint, Flex, Layout, Rect};

use super::settings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Log,
    Details,
    Hex,
}

impl Panel {
    pub fn cycle(self, forward: bool, show_hex: bool) -> Self {
        match (self, forward) {
            (Self::Log, true) | (Self::Hex, false) => Self::Details,
            (Self::Details, false) | (Self::Hex, true) => Self::Log,
            _ if show_hex => Self::Hex,
            (Self::Log, false) => Self::Details,
            (Self::Details, true) => Self::Log,
        }
    }
}

// Empty rectangles are hidden. The same geometry drives rendering, focus and Help.
#[derive(Clone, Copy, Debug, Default)]
pub struct Panels {
    pub log: Rect,
    pub stats: Rect,
    pub details: Rect,
    pub hex: Rect,
}

impl Panels {
    pub fn area(&self, panel: Panel) -> Rect {
        match panel {
            Panel::Log => self.log,
            Panel::Details => self.details,
            Panel::Hex => self.hex,
        }
    }

    pub fn new(
        area: Rect,
        options: settings::Layout,
        focus: Panel,
        fullscreen: bool,
        prefer_hex: bool,
    ) -> Self {
        // A 32-cell pane fits an offset and eight hexadecimal bytes, or a
        // timestamp, direction and short packet name. Keep a border even in fixed mode.
        let min = if options.adaptive { 32 } else { 3 };
        let mut panels = Self::default();
        if fullscreen || area.width < 2 * min {
            match focus {
                Panel::Log => panels.log = area,
                Panel::Hex if options.show_hex => panels.hex = area,
                _ => panels.details = area,
            }
        } else {
            let both = options.show_hex && area.width >= 3 * min;
            let right_min = if both { 2 * min } else { min };
            let preferred =
                (u32::from(area.width) * u32::from(options.log_width_percent) + 50) / 100;
            let width = (preferred as u16).clamp(min, area.width - right_min);
            panels.log = Rect { width, ..area };
            let right = Rect::new(panels.log.right(), area.y, area.width - width, area.height);
            if both {
                let hex = (right.width / 2).min(58);
                panels.details = Rect {
                    width: right.width - hex,
                    ..right
                };
                panels.hex = Rect {
                    x: panels.details.right(),
                    width: hex,
                    ..right
                };
            } else if options.show_hex
                && (focus == Panel::Hex || (focus == Panel::Log && prefer_hex))
            {
                panels.hex = right;
            } else {
                panels.details = right;
            }
        }
        // A short log still needs a title, a footer and space to browse.
        if options.show_stats && !fullscreen && panels.log.height >= 8 {
            panels.log.height -= 3;
            panels.stats = Rect {
                y: panels.log.bottom(),
                height: 3,
                ..panels.log
            };
        }
        panels
    }
}

#[allow(dead_code)]
pub enum Values<const N: usize> {
    Lengths([u16; N]),
    Percentages([u16; N]),
    Ratios([(u32, u32); N]),
    Maxes([u16; N]),
    Mins([u16; N]),
    Fills([u16; N]),
}

fn generate_constraints<const N: usize>(values: Values<N>) -> Vec<Constraint> {
    match values {
        Values::Percentages(percentages) => Constraint::from_percentages(percentages),
        Values::Lengths(lengths) => Constraint::from_lengths(lengths),
        Values::Ratios(ratios) => Constraint::from_ratios(ratios),
        Values::Maxes(maxes) => Constraint::from_maxes(maxes),
        Values::Mins(mins) => Constraint::from_mins(mins),
        Values::Fills(fills) => Constraint::from_fills(fills),
    }
}

pub fn split_vertical<const N: usize>(area: Rect, values: Values<N>) -> [Rect; N] {
    let constraints = generate_constraints(values);
    Layout::vertical(constraints).areas(area)
}

pub fn split_horizontal<const N: usize>(area: Rect, values: Values<N>) -> [Rect; N] {
    let constraints = generate_constraints(values);
    Layout::horizontal(constraints).areas(area)
}

pub fn center(area: Rect, horizontal: Constraint, vertical: Constraint) -> Rect {
    let [area] = Layout::horizontal([horizontal])
        .flex(Flex::Center)
        .areas(area);
    let [area] = Layout::vertical([vertical]).flex(Flex::Center).areas(area);
    area
}
