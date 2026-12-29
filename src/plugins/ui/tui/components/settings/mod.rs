//! Edits are local to the dialog. Only a successful Save replaces the active profile.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;
use tokio::task::JoinHandle;

use super::tabs::Tabs;
use crate::plugins::ui::tui::settings::{Settings, Theme};

mod render;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Hex,
    Observer,
    Layout,
}

impl Tab {
    fn options(self) -> &'static [OptionKey] {
        use OptionKey::*;
        match self {
            Self::General => &[Theme, AdditionalMarkers],
            Self::Hex => &[HexMarkers],
            Self::Observer => &[Duration, Animation, ChangeMarkers],
            Self::Layout => &[Adaptive, ShowHex, ShowStats, LogWidth],
        }
    }

    fn reset(self, draft: &mut Settings) {
        match self {
            Self::General => draft.general = Default::default(),
            Self::Hex => draft.hex = Default::default(),
            Self::Observer => draft.object_observer = Default::default(),
            Self::Layout => draft.layout = Default::default(),
        }
    }
}

#[derive(Clone, Copy)]
enum OptionKey {
    Theme,
    AdditionalMarkers,
    HexMarkers,
    Duration,
    Animation,
    ChangeMarkers,
    Adaptive,
    ShowHex,
    ShowStats,
    LogWidth,
}

impl OptionKey {
    fn compact(self) -> (&'static str, &'static str) {
        match self {
            Self::Theme => ("Theme", "TUI colors and contrast."),
            Self::AdditionalMarkers => ("Markers", "Mark focus and selection."),
            Self::HexMarkers => ("Markers", "E event · F filter · S selection."),
            Self::Duration => ("Duration", "Time to keep changes visible."),
            Self::Animation => ("Fade", "Fade changed values over time."),
            Self::ChangeMarkers => ("Markers", "Mark changed values with *."),
            Self::Adaptive => ("Adaptive", "Fit panels to the terminal."),
            Self::ShowHex => ("HEX", "Show the HEX panel."),
            Self::ShowStats => ("Stats", "Show counts below the log."),
            Self::LogWidth => ("Log width", "Preferred log width."),
        }
    }

    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Theme => (
                "Theme",
                "Choose the colors and contrast used throughout the TUI.",
            ),
            Self::AdditionalMarkers => (
                "Additional markers",
                "Mark the focused panel, selected rows and active controls with symbols.",
            ),
            Self::HexMarkers => (
                "Highlight markers",
                "Show E for event, F for filter and S for selection below each affected byte. One byte can have several markers.",
            ),
            Self::Duration => (
                "Highlight duration",
                "How long changed fields remain highlighted after receiving an object update.",
            ),
            Self::Animation => (
                "Highlight animation",
                "Fade changed values gradually. Turn off to keep the full highlight until it expires.",
            ),
            Self::ChangeMarkers => (
                "Change markers",
                "Show a star next to each recently changed value in Object Observer.",
            ),
            Self::Adaptive => (
                "Adaptive layout",
                "Show fewer panels when space is limited. Use Tab to switch between panels.",
            ),
            Self::ShowHex => (
                "Show HEX",
                "Include packet bytes in the layout and in the Tab cycle.",
            ),
            Self::ShowStats => (
                "Show statistics",
                "Show packet and message counts below the log when there is room.",
            ),
            Self::LogWidth => (
                "Log column width",
                "Preferred share of the screen for Packets or Activity. Narrow layouts may adjust it temporarily.",
            ),
        }
    }

    fn value(self, settings: Settings) -> String {
        let observer = settings.object_observer;
        let enabled = match self {
            Self::Theme => {
                return match settings.general.theme {
                    Theme::Default => "Default",
                    Theme::HighContrast => "High contrast",
                    Theme::Monochrome => "Monochrome",
                }
                .into();
            }
            Self::Duration => return format!("{} ms", observer.highlight_duration_ms),
            Self::AdditionalMarkers => settings.general.additional_markers,
            Self::HexMarkers => settings.hex.highlight_markers,
            Self::Animation => observer.highlight_animation,
            Self::ChangeMarkers => observer.change_markers,
            Self::Adaptive => settings.layout.adaptive,
            Self::ShowHex => settings.layout.show_hex,
            Self::ShowStats => settings.layout.show_stats,
            Self::LogWidth => return format!("{}%", settings.layout.log_width_percent),
        };
        if enabled { "On" } else { "Off" }.into()
    }

    fn edit(self, draft: &mut Settings) -> Option<Editor> {
        let toggle = |value: &mut bool| {
            *value = !*value;
            None
        };
        let choices: Vec<_> = match self {
            Self::Theme => [Theme::Default, Theme::HighContrast, Theme::Monochrome]
                .into_iter()
                .map(|theme| {
                    let mut choice = *draft;
                    choice.general.theme = theme;
                    choice
                })
                .collect(),
            Self::Duration => {
                // A custom duration from the profile must remain selectable.
                let mut times = vec![
                    500,
                    1000,
                    2000,
                    3000,
                    5000,
                    10000,
                    30000,
                    draft.object_observer.highlight_duration_ms,
                ];
                times.sort_unstable();
                times.dedup();
                times
                    .into_iter()
                    .map(|ms| {
                        let mut choice = *draft;
                        choice.object_observer.highlight_duration_ms = ms;
                        choice
                    })
                    .collect()
            }
            Self::AdditionalMarkers => return toggle(&mut draft.general.additional_markers),
            Self::HexMarkers => return toggle(&mut draft.hex.highlight_markers),
            Self::Animation => return toggle(&mut draft.object_observer.highlight_animation),
            Self::ChangeMarkers => return toggle(&mut draft.object_observer.change_markers),
            Self::Adaptive => return toggle(&mut draft.layout.adaptive),
            Self::ShowHex => return toggle(&mut draft.layout.show_hex),
            Self::ShowStats => return toggle(&mut draft.layout.show_stats),
            Self::LogWidth => {
                let mut widths: Vec<_> = (20..=80).step_by(5).collect();
                widths.push(draft.layout.log_width_percent);
                widths.sort_unstable();
                widths.dedup();
                widths
                    .into_iter()
                    .map(|width| {
                        let mut choice = *draft;
                        choice.layout.log_width_percent = width;
                        choice
                    })
                    .collect()
            }
        };
        Some(Editor {
            original: *draft,
            selected: choices.iter().position(|choice| choice == draft).unwrap(),
            choices,
        })
    }
}

struct Editor {
    original: Settings,
    choices: Vec<Settings>,
    selected: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Options,
    Reset,
    Save,
}

pub struct Dialog {
    pub draft: Settings,
    tabs: &'static [Tab],
    strip: Tabs,
    active: usize,
    row: usize,
    focus: Focus,
    editor: Option<Editor>,
    error: Option<String>,
    task: Option<JoinHandle<anyhow::Result<()>>>,
}

impl Dialog {
    pub fn new(saved: Settings, observer: bool) -> Self {
        Self {
            draft: saved,
            tabs: if observer {
                &[Tab::General, Tab::Hex, Tab::Observer, Tab::Layout]
            } else {
                &[Tab::General, Tab::Hex, Tab::Layout]
            },
            strip: Tabs::default(),
            active: 0,
            row: 0,
            focus: Focus::Options,
            editor: None,
            error: None,
            task: None,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tabs[self.active]
    }

    fn save(&mut self, path: &Path) {
        self.editor = None;
        self.error = None;
        let draft = self.draft;
        let path = path.to_owned();
        self.task = Some(tokio::task::spawn_blocking(move || draft.write(&path)));
    }

    // True closes the dialog without committing the draft.
    pub fn key(&mut self, key: KeyEvent, path: &Path) -> bool {
        if self.task.is_some() {
            return false;
        }
        if let Some(editor) = &mut self.editor {
            let count = editor.choices.len();
            match key.code {
                KeyCode::Esc => {
                    self.draft = editor.original;
                    self.editor = None;
                }
                KeyCode::Char(' ') => self.editor = None,
                // The highlighted choice is already part of the preview.
                KeyCode::Enter => self.save(path),
                KeyCode::Up | KeyCode::Down | KeyCode::Home | KeyCode::End => {
                    editor.selected = match key.code {
                        KeyCode::Up => (editor.selected + count - 1) % count,
                        KeyCode::Down => (editor.selected + 1) % count,
                        KeyCode::Home => 0,
                        _ => count - 1,
                    };
                    self.draft = editor.choices[editor.selected];
                }
                _ => {}
            }
            return false;
        }
        let options = self.tab().options();
        match key.code {
            KeyCode::Esc => return true,
            KeyCode::Left | KeyCode::Right => {
                let count = self.tabs.len();
                let step = if key.code == KeyCode::Right {
                    1
                } else {
                    count - 1
                };
                self.active = (self.active + step) % count;
                self.row = 0;
                self.focus = Focus::Options;
            }
            KeyCode::Up | KeyCode::Down => {
                let count = options.len();
                let step = if key.code == KeyCode::Down {
                    1
                } else {
                    count - 1
                };
                self.row = (self.row + step) % count;
                self.focus = Focus::Options;
            }
            KeyCode::BackTab | KeyCode::Tab => {
                let back =
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
                use Focus::*;
                self.focus = match (self.focus, back) {
                    (Options, false) | (Save, true) => Reset,
                    (Reset, false) | (Options, true) => Save,
                    _ => Options,
                };
            }
            KeyCode::Char(' ') | KeyCode::Enter => match self.focus {
                Focus::Options if key.code == KeyCode::Char(' ') => {
                    self.editor = options[self.row].edit(&mut self.draft)
                }
                Focus::Reset => self.tab().reset(&mut self.draft),
                Focus::Options | Focus::Save => self.save(path),
            },
            _ => return false,
        }
        self.error = None;
        false
    }

    // Disk I/O never holds up the packet receiver. Keep the dialog open on failure.
    pub async fn saved(&mut self, closing: bool) -> bool {
        if !self
            .task
            .as_ref()
            .is_some_and(|task| closing || task.is_finished())
        {
            return false;
        }
        match self
            .task
            .take()
            .unwrap()
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r)
        {
            Ok(()) => true,
            Err(error) => {
                self.error = Some(format!("Save failed · {error}"));
                false
            }
        }
    }
}
