use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::prelude::{Line, Span, Style, Stylize};
use ratatui::widgets::{Block, Clear, Padding, Paragraph};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::task::JoinHandle;

use crate::plugins::recording::{Mode, Recorder, filename};
use crate::plugins::tui::layout::center;
use crate::plugins::tui::theme::{
    EXCLUDED_FG, HEADER_BG, HEADER_FG, MUTED, PANEL_BG, PIN_FG, focus_style,
};

#[derive(Default)]
pub struct Save {
    pub recorder: Option<Arc<Recorder>>,
    pub open: bool,
    name: String,
    replace: bool,
    error: Option<String>,
    task: Option<JoinHandle<anyhow::Result<()>>>,
    saved: bool,
}

impl Save {
    pub fn key(&mut self, key: KeyEvent) -> bool {
        let Some(recorder) = &self.recorder else {
            return false;
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if !self.open {
            if !ctrl || !matches!(key.code, KeyCode::Char('s' | 'S')) {
                return false;
            }
            self.open = true;
            if self.task.is_none() {
                let mut path = recorder.settings.directory.join(filename());
                if recorder.path.as_deref() == Some(&path) {
                    path.set_file_name("session-copy.ten");
                }
                self.name = path.to_string_lossy().into_owned();
                self.replace = true;
                self.saved = false;
                self.error = None;
            }
            return true;
        }
        if key.code == KeyCode::Esc {
            self.open = false;
            return true;
        }
        if self.task.is_some() {
            return true;
        }
        if self.saved {
            self.open = false;
            return true;
        }
        self.error = None;
        match key.code {
            KeyCode::Enter => {
                if self.name.trim().is_empty() {
                    self.error = Some("Enter a file name".into());
                    return true;
                }
                let mut path = PathBuf::from(&self.name);
                if path.extension().is_none() {
                    path.set_extension("ten");
                    self.name = path.to_string_lossy().into_owned();
                }
                let recorder = recorder.clone();
                self.task = Some(tokio::spawn(async move { recorder.save(path).await }));
            }
            KeyCode::Char('u') if ctrl => self.name.clear(),
            KeyCode::Backspace => {
                if self.replace {
                    self.name.clear();
                } else {
                    self.name.pop();
                }
                self.replace = false;
            }
            KeyCode::Char(c) if !ctrl && !c.is_control() => {
                if self.replace {
                    self.name.clear();
                }
                self.name.push(c);
                self.replace = false;
            }
            KeyCode::End | KeyCode::Right => self.replace = false,
            _ => {}
        }
        true
    }

    pub async fn poll(&mut self, closing: bool) {
        if self
            .task
            .as_ref()
            .is_some_and(|job| closing || job.is_finished())
        {
            let job = self.task.take().unwrap();
            match job.await.map_err(anyhow::Error::from).and_then(|r| r) {
                Ok(()) => self.saved = true,
                Err(err) => {
                    self.error = Some(format!("Save failed · {err}"));
                    self.open = true;
                }
            }
        }
    }

    pub fn hint(&self) -> Vec<Span<'static>> {
        let Some(recorder) = &self.recorder else {
            return if cfg!(feature = "replay") {
                vec![Span::raw("   Offline replay").fg(PIN_FG)]
            } else {
                Vec::new()
            };
        };
        let status = if self.task.is_some() {
            "Saving…"
        } else if self.saved {
            "Saved"
        } else {
            match recorder.settings.mode {
                Mode::Temporary => "Temporary",
                Mode::Persistent => "Recording",
                Mode::Memory => "Memory only",
            }
        };
        let mut line = vec![
            Span::raw("   Ctrl+S ").fg(PIN_FG).bold(),
            Span::raw(format!("Save session · {status} ")).fg(MUTED),
        ];
        if let Some(error) = recorder.error() {
            line.push(
                Span::raw(format!(" Recording stopped · {error} "))
                    .fg(EXCLUDED_FG)
                    .bold(),
            );
        }
        line
    }

    pub fn render(&self, frame: &mut Frame, rect: Rect) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        if !self.open {
            return;
        }
        let area = center(rect, Constraint::Length(76), Constraint::Length(11));
        let info = recorder.summary();
        let ms = info.elapsed_ms;
        let size = info.bytes as f64 / 1048576.;
        let detail = format!(
            "{} packets   {:02}:{:02}:{:02}.{:03}   {:.2} MiB in closed blocks",
            info.packets,
            ms / 3600000,
            ms / 60000 % 60,
            ms / 1000 % 60,
            ms % 1000,
            size
        );
        let source = if info.labels.is_empty() {
            "Waiting for game traffic".into()
        } else {
            info.labels.join(" · ")
        };
        let width = (area.width as usize).saturating_sub(8);
        let skip = self.name.chars().count().saturating_sub(width);
        let text: String = self.name.chars().skip(skip).collect();
        let field = if self.replace {
            Span::styled(text, focus_style())
        } else {
            Span::raw(format!("{text}▏")).fg(HEADER_FG).bg(HEADER_BG)
        };
        let status = if let Some(error) = &self.error {
            Span::raw(error).fg(EXCLUDED_FG)
        } else if self.saved {
            Span::raw("Session saved").fg(PIN_FG).bold()
        } else if self.task.is_some() {
            Span::raw("Saving…   Esc hides this window").fg(PIN_FG)
        } else if let Some(error) = recorder.error() {
            Span::raw(format!("Partial recording · {error}")).fg(EXCLUDED_FG)
        } else {
            Span::raw("Includes all recorded game packets, regardless of view filters.").fg(MUTED)
        };
        let keys = if self.saved || self.task.is_some() {
            " Esc Close "
        } else {
            " Enter Save   Ctrl+U Clear   Esc Cancel "
        };
        let box_style = Block::bordered()
            .style(Style::new().bg(PANEL_BG).fg(PIN_FG))
            .padding(Padding::horizontal(2))
            .title(" Save session ")
            .title_bottom(Line::from(keys).centered());
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(source).bold().fg(HEADER_FG),
                Line::from(detail).fg(MUTED),
                Line::default(),
                Line::from("File").fg(PIN_FG),
                Line::from(field),
                Line::default(),
                Line::from(status),
                Line::from("Existing files are never overwritten.").fg(MUTED),
            ])
            .block(box_style),
            area,
        );
    }
}
