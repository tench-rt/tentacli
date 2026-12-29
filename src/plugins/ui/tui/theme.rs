use crate::client::ActivityTransition;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};

use super::settings::{General, Theme};

impl Theme {
    // Apply the palette at the frame boundary. Cached history rows and packet
    // details can then be previewed and reverted without rebuilding their data.
    pub fn apply(self, buffer: &mut Buffer, area: Rect) {
        if self == Self::Default {
            return;
        }
        let mono = self == Self::Monochrome;
        for pos in area.positions() {
            let cell = &mut buffer[pos];
            let accent = match cell.bg {
                SELECTED_BG | LIST_HIGHLIGHT_BG => Some(Color::Yellow),
                FOCUS_BG | JSON_HIGHLIGHT_BG => Some(Color::LightCyan),
                MATCH_BG => Some(Color::LightYellow),
                EXCLUDED_FG => Some(Color::LightRed),
                PIN_FG => Some(Color::LightGreen),
                HEADER_FG | Color::LightYellow | Color::White => Some(Color::White),
                // Selected object types and dialog tabs reverse their own accent.
                _ if cell.fg == PANEL_BG => Some(Color::White),
                _ => None,
            };
            if let Some(bg) = accent {
                cell.fg = Color::Black;
                cell.bg = if mono { Color::White } else { bg };
            } else {
                cell.fg = match cell.fg {
                    _ if mono => Color::White,
                    PIN_FG | Color::LightGreen => Color::LightGreen,
                    EXCLUDED_FG | Color::LightRed | Color::Red => Color::LightRed,
                    TITLE_FG | MATCH_BG | Color::Yellow => Color::LightYellow,
                    FOCUS_BG | Color::LightCyan => Color::LightCyan,
                    _ => Color::White,
                };
                cell.bg = Color::Black;
            }
        }
    }
}

pub fn panel_focus(frame: &mut Frame, area: Rect, general: General) {
    if area.is_empty() {
        return;
    }
    mark_border(
        frame,
        area,
        FOCUS_BG,
        general.additional_markers || general.theme != Theme::Default,
    );
}

// Preserve titles and shortcut labels already drawn on the border.
pub fn mark_border(frame: &mut Frame, area: Rect, accent: Color, thick: bool) {
    let buffer = frame.buffer_mut();
    let mut mark = |x, y| {
        let cell = &mut buffer[(x, y)];
        let symbol = match cell.symbol() {
            "╭" | "┌" | "┏" => "┏",
            "╮" | "┐" | "┓" => "┓",
            "╰" | "└" | "┗" => "┗",
            "╯" | "┘" | "┛" => "┛",
            "─" | "━" => "━",
            "│" | "┃" => "┃",
            _ => return,
        };
        cell.set_fg(accent);
        if thick {
            cell.set_symbol(symbol);
        }
    };
    for x in area.left()..area.right() {
        mark(x, area.top());
        mark(x, area.bottom() - 1);
    }
    for y in area.top()..area.bottom() {
        mark(area.left(), y);
        mark(area.right() - 1, y);
    }
}

pub fn activity_color(transition: ActivityTransition) -> Color {
    match transition {
        ActivityTransition::Appeared => Color::Rgb(156, 228, 123),
        ActivityTransition::LeftView => Color::Rgb(255, 191, 105),
        ActivityTransition::Destroyed => Color::Rgb(255, 115, 132),
        ActivityTransition::Other => PIN_FG,
    }
}

pub const TITLE_FG: Color = Color::Rgb(255, 160, 40);
pub const TITLE_BG: Color = Color::Rgb(50, 25, 0);

pub const KEY_BTN_FG: Color = Color::Rgb(230, 230, 230);
pub const KEY_BTN_BG: Color = Color::Rgb(60, 60, 60);

pub const LIST_HIGHLIGHT_FG: Color = Color::Rgb(0, 60, 40);
pub const LIST_HIGHLIGHT_BG: Color = Color::Rgb(100, 220, 150);

pub const BLACK_BG: Color = Color::Rgb(0, 0, 0);

pub const JSON_HIGHLIGHT_FG: Color = Color::Rgb(0, 0, 0);
pub const JSON_HIGHLIGHT_BG: Color = Color::Rgb(210, 210, 210);

pub const HEX_HIGHLIGHT_FG: Color = Color::Rgb(0, 0, 0);
pub const HEX_HIGHLIGHT_BG: Color = Color::Rgb(210, 210, 210);

pub const APP_TITLE_FG: Color = Color::LightGreen;

pub const PANEL_BG: Color = Color::Rgb(13, 20, 32);
pub const ROW_BG: Color = Color::Rgb(19, 30, 45);
pub const ALT_ROW_BG: Color = Color::Rgb(27, 41, 58);
pub const HEADER_BG: Color = Color::Rgb(41, 59, 82);
pub const HEADER_FG: Color = Color::Rgb(221, 234, 248);
pub const MUTED: Color = Color::Rgb(164, 185, 210);
pub const DIVIDER: Color = Color::Rgb(78, 101, 129);
pub const SELECTED_BG: Color = Color::Rgb(36, 76, 126);
pub const FOCUS_BG: Color = Color::Rgb(133, 201, 255);
pub const PIN_FG: Color = Color::Rgb(87, 232, 214);
pub const EXCLUDED_FG: Color = Color::Rgb(255, 131, 102);
pub const EXCLUDED_BG: Color = Color::Rgb(68, 28, 28);
pub const MATCH_BG: Color = Color::Rgb(255, 202, 83);
pub const MATCH_FG: Color = Color::Rgb(35, 25, 4);
pub const RECORD_BG: Color = Color::Rgb(68, 48, 14);

pub fn match_style() -> Style {
    Style::new().fg(MATCH_FG).bg(MATCH_BG).bold()
}

pub fn excluded_style(highlight: bool) -> Style {
    if highlight {
        Style::new().fg(PANEL_BG).bg(EXCLUDED_FG).bold()
    } else {
        Style::new().fg(EXCLUDED_FG).bg(EXCLUDED_BG).bold()
    }
}

pub fn focus_style() -> Style {
    Style::new().fg(PANEL_BG).bg(FOCUS_BG).bold()
}

// Use the same swatch for a type in the sidebar, the table and packet details.
pub fn object_style(kind: &str, selected: bool) -> Style {
    let (r, g, b) = match kind {
        "Human" | "Player" => (128, 200, 255),
        "Animal" | "Pet" | "Team" => (159, 228, 123),
        "Item" => (215, 173, 255),
        "Mobile" | "NPC" | "Speaker" => (255, 175, 125),
        "Multi" | "GameObject" | "Mover" => (115, 218, 234),
        "Damageable" | "DynamicObject" | "Portal" => (244, 154, 216),
        "Monster" | "Corpse" => (255, 135, 148),
        "Missile" => (255, 165, 92),
        "Container" | "Event" => (239, 209, 137),
        _ => (194, 206, 226),
    };
    if selected {
        return Style::new().fg(PANEL_BG).bg(Color::Rgb(r, g, b)).bold();
    }
    Style::new()
        .fg(Color::Rgb(r, g, b))
        .bg(Color::Rgb(r / 6, g / 6, b / 6))
        .bold()
}
