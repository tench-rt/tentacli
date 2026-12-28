use super::{Objects, Pane};
use crate::plugins::ui::tui::components::help::{Group, Help};
use crate::plugins::ui::tui::components::shortcuts::{Shortcut, filter, shortcut};

const VIEW: Shortcut = shortcut("Enter", "View").explain("Pin and inspect the selected object");

impl Objects {
    pub fn available(&self) -> bool {
        !self.sources.is_empty()
    }

    pub(super) fn group(&self) -> Group {
        if self.show_excluded {
            Group::Exclusions
        } else if self.observing {
            Group::Observer
        } else if self.searching {
            Group::Search
        } else {
            Group::Viewer
        }
    }

    pub fn add_help(&self, help: &mut Help) {
        let active = |group| self.opened && self.group() == group;
        help.section(
            Group::Viewer,
            self.viewer_shortcuts(),
            active(Group::Viewer),
        );
        help.section(
            Group::Observer,
            self.observer_shortcuts(),
            active(Group::Observer),
        );
        help.section(
            Group::Search,
            self.search_shortcuts(),
            active(Group::Search),
        );
        help.section(
            Group::Exclusions,
            self.excluded_shortcuts(),
            active(Group::Exclusions),
        );
    }

    pub(super) fn search_shortcuts(&self) -> [Shortcut; 7] {
        let multiple = self.rows.len() > 1;
        [
            VIEW.hint_if(!self.rows.is_empty()),
            shortcut("↑↓", "Select")
                .explain("Select a match")
                .hint_if(multiple),
            shortcut("Tab", "List").explain("Return to the list and keep the search"),
            shortcut("Esc", "Clear search"),
            shortcut("Backspace", "Delete the last character").hint_if(false),
            shortcut("PgUp/Dn", "Page").hint_if(multiple),
            shortcut("Home/End", "First/last").hint_if(multiple),
        ]
    }

    pub(super) fn excluded_shortcuts(&self) -> [Shortcut; 6] {
        let any = !self.exclusions.is_empty();
        [
            shortcut("Enter", "Restore")
                .explain("Restore the selection (also X)")
                .hint_if(any),
            shortcut("Esc", "Back").explain("Go back (also E or Tab)"),
            shortcut("C", "Restore all").hint_if(any),
            shortcut("↑↓", "Select").hint_if(any),
            shortcut("PgUp/Dn", "Page").hint_if(any),
            shortcut("Home/End", "First/last").hint_if(any),
        ]
    }

    pub(super) fn viewer_shortcuts(&self) -> [Shortcut; 14] {
        let row = self.rows.get(self.selected);
        let active = row.is_some_and(|r| self.filter == Some(r.key()));
        let pinned = row.is_some_and(|r| self.pins.iter().any(|pin| pin.key == r.key()));
        let reset =
            (self.filter.is_some() && !active) || !self.search.is_empty() || self.kind.is_some();
        [
            shortcut("Tab", "Observer").explain("Switch to Object Observer"),
            filter(active).hint_if(row.is_some()),
            shortcut("X", "Exclude")
                .explain("Exclude this object")
                .hint_if(row.is_some()),
            shortcut("Shift+X", "Exclude type")
                .explain("Exclude this object type")
                .hint_if(row.is_some()),
            VIEW.hint_if(row.is_some()),
            shortcut("Space", if pinned { "Unpin" } else { "Pin" })
                .explain("Pin or unpin (also P)")
                .hint_if(row.is_some()),
            shortcut("C", "Reset filters").hint_if(reset),
            shortcut("←→", "Type").explain("Switch object type"),
            shortcut("/", "Find").explain("Find by name or ID"),
            shortcut("Esc", "Close"),
            shortcut("E", "Exclusions"),
            shortcut("↑↓", "Select"),
            shortcut("PgUp/Dn", "Page"),
            shortcut("Home/End", "First/last"),
        ]
    }

    pub(super) fn observer_shortcuts(&self) -> Vec<Shortcut> {
        let pin = self.pins.get(self.current);
        let active = pin.is_some_and(|p| self.filter == Some(p.key));
        let state = self.pane == Pane::State;
        let mut keys = vec![shortcut("Tab", "Viewer").explain("Switch to Object Viewer")];
        if let Some(pin) = pin {
            if !pin.history_hint().is_empty() {
                keys.push(shortcut("H", pin.history_hint()));
            }
            if !state && !pin.show_events && pin.field_filter.is_none() {
                keys.push(
                    shortcut("G", "Expand/fold").explain("Expand or fold changes from one update"),
                );
            }
            keys.push(
                shortcut(
                    "/",
                    if pin.field_filter.is_some() && !state {
                        "All fields"
                    } else {
                        "Filter field"
                    },
                )
                .explain("Show changes to the selected field only, or clear the field filter")
                .hint_if(state || !pin.show_events),
            );
        }
        keys.extend([
            filter(active).hint_if(pin.is_some()),
            shortcut(
                "Enter",
                if state {
                    "Focus history"
                } else {
                    "Focus state"
                },
            )
            .explain("Switch state/history focus")
            .hint_if(pin.is_some()),
            shortcut(
                "↑↓",
                if state {
                    "Scroll state"
                } else {
                    "Scroll history"
                },
            )
            .explain("Scroll the focused pane")
            .hint_if(pin.is_some()),
            shortcut("Space", "Unpin")
                .explain("Unpin this object (also P)")
                .hint_if(pin.is_some()),
            shortcut("X", "Exclude")
                .explain("Exclude this object")
                .hint_if(pin.is_some()),
            shortcut("Shift+X", "Exclude type").hint_if(pin.is_some()),
            shortcut("←→", "Pins")
                .explain("Switch between pinned objects")
                .hint_if(pin.is_some()),
            shortcut("C", "Reset filter").hint_if(self.filter.is_some() && !active),
            shortcut("PgUp/Dn", "Page").hint_if(pin.is_some()),
            shortcut("Home/End", "Top/bottom").hint_if(pin.is_some()),
            shortcut(
                "Esc",
                if pin.is_some_and(|p| p.field_filter.is_some()) {
                    "Clear field"
                } else {
                    "Close"
                },
            ),
            shortcut("E", "Exclusions"),
        ]);
        keys
    }
}
