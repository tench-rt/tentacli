//! A view supplies both its compact footer and its section in keyboard help.

use ratatui::prelude::{Line, Span, Stylize};

use crate::plugins::ui::tui::theme::{HEADER_FG, KEY_BTN_BG, KEY_BTN_FG};

#[derive(Clone, Copy)]
pub struct Shortcut {
    pub(super) key: &'static str,
    label: &'static str,
    pub(super) description: &'static str,
}

pub const fn shortcut(key: &'static str, label: &'static str) -> Shortcut {
    Shortcut {
        key,
        label,
        description: label,
    }
}

impl Shortcut {
    pub const fn explain(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    // Some actions are useful to discover before a suitable row is selected.
    pub fn hint_if(mut self, show: bool) -> Self {
        if !show {
            self.label = "";
        }
        self
    }

    pub fn append(self, line: &mut Line<'static>, width: u16) -> bool {
        if self.label.is_empty() {
            return false;
        }
        let key = Span::raw(format!(" {} ", self.key))
            .fg(KEY_BTN_FG)
            .bg(KEY_BTN_BG)
            .bold();
        let label = Span::raw(format!(" {} ", self.label)).fg(HEADER_FG);
        if line.width() + key.width() + label.width() > usize::from(width) {
            return false;
        }
        line.spans.extend([key, label]);
        true
    }
}

pub const INSPECT: Shortcut = shortcut("→", "Inspect packet").explain("Inspect JSON and HEX");
pub const OBJECTS: Shortcut = shortcut("O", "Objects").explain("Open or close the object browser");
pub const HELP: Shortcut = shortcut("F1/?", "Help").explain("Show shortcuts (F1 in text fields)");
pub const F1_HELP: Shortcut = shortcut("F1", "Help");
pub const SETTINGS: Shortcut = shortcut("F2", "Settings").explain("Open TUI settings");
pub const FULLSCREEN: Shortcut =
    shortcut("F3", "Expand").explain("Expand the focused panel or restore the layout");
pub const PANELS: Shortcut =
    shortcut("Tab", "Panel").explain("Next panel (Shift+Tab for previous), also in full screen");
pub const QUIT: Shortcut = shortcut("q", "Quit");
pub const SAVE: Shortcut = shortcut("Ctrl+S", "Save session");

pub fn filter(active: bool) -> Shortcut {
    if active {
        shortcut("F", "Clear filter")
    } else {
        shortcut("F", "Filter packets").explain("Filter by selected object ID")
    }
}

pub fn hints(keys: impl IntoIterator<Item = Shortcut>, width: u16) -> Line<'static> {
    let mut line = Line::default();
    for key in keys {
        key.append(&mut line, width);
    }
    line.centered()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_fit_whole_actions_and_keep_shorter_commands_visible() {
        let keys = [shortcut("↑↓", "Browse"), SAVE, HELP];
        let compact = hints([keys[0], HELP], 80);
        let width = compact.width() as u16;
        assert_eq!(hints(keys, width), compact);
        assert_eq!(hints(keys, width - 1), hints([keys[0]], 80));
        for width in 0..=80 {
            assert!(hints(keys, width).width() <= usize::from(width));
        }
    }
}
