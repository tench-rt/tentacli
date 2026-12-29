use std::collections::{BTreeMap, BTreeSet};

use tokio::sync::oneshot;

use super::{Key, Objects, Row, observer::HISTORY};
use crate::client::ObjectRow;
use crate::plugins::ui::tui::components::log_viewer::{LogViewer, ObjectWindow, TimeRange};

pub(super) struct Timeline {
    pub range: TimeRange,
    pub rows: BTreeMap<Key, ObjectRow>,
    pub pending: Option<oneshot::Receiver<anyhow::Result<ObjectWindow>>>,
    pub error: Option<String>,
    revision: usize,
    pub pins: BTreeSet<Key>,
}

impl Objects {
    pub fn sync_range(&mut self, log: &LogViewer) {
        let Some(range) = log.history.query.range else {
            if self.timeline.take().is_some() {
                for pin in self.pins.iter_mut().chain(&mut self.paused) {
                    pin.restore();
                }
                self.reset_scroll();
                self.rows.clear();
                self.refreshed = None;
                self.refresh();
            }
            return;
        };
        let changed = self.timeline.as_ref().is_none_or(|t| t.range != range);
        if changed {
            // Drop the receiver of a superseded scan and never show live data
            // while its replacement is reading cold pages.
            self.timeline = None;
            self.rows.clear();
            self.kinds.clear();
            self.reset_scroll();
            for pin in self.pins.iter_mut().chain(&mut self.paused) {
                pin.historical(range, None, Default::default(), &self.exclusions);
            }
        }
        let revision = log.history.object_revision;
        if let Some(timeline) = &mut self.timeline {
            if let Some(task) = &mut timeline.pending {
                match task.try_recv() {
                    Err(oneshot::error::TryRecvError::Empty) => return,
                    Err(_) => self.install(Err(anyhow::anyhow!("Object history interrupted"))),
                    Ok(result) => self.install(result),
                }
            }
            let timeline = self.timeline.as_ref().unwrap();
            if timeline.revision == revision
                && self.pins.iter().all(|p| timeline.pins.contains(&p.key))
            {
                return;
            }
        }
        let pins: BTreeSet<_> = self.pins.iter().map(|p| p.key).collect();
        let history = log.object_history(range);
        let timeline = self.timeline.get_or_insert_with(|| Timeline {
            range,
            rows: BTreeMap::new(),
            pending: None,
            error: None,
            revision,
            pins: BTreeSet::new(),
        });
        timeline.revision = revision;
        timeline.pins = pins.clone();
        let (sender, receiver) = oneshot::channel();
        timeline.pending = Some(receiver);
        tokio::task::spawn_blocking(move || {
            let result = history.collect(&pins, HISTORY, || sender.is_closed());
            let _ = sender.send(result);
        });
    }

    fn install(&mut self, result: anyhow::Result<ObjectWindow>) {
        let timeline = self.timeline.as_mut().unwrap();
        timeline.pending = None;
        match result {
            Ok(mut window) => {
                timeline.error = None;
                window
                    .rows
                    .retain(|(label, _), _| self.sources.contains_key(label));
                timeline.rows = window.rows;
                for pin in &mut self.pins {
                    let trace = window.traces.remove(&pin.key).unwrap_or_default();
                    pin.historical(
                        timeline.range,
                        timeline.rows.get(&pin.key),
                        trace,
                        &self.exclusions,
                    );
                }
            }
            Err(error) => {
                timeline.error = Some(format!("Object history: {error}"));
                timeline.rows.clear();
            }
        }
        self.refresh();
    }

    pub(super) fn historical_rows(&self) -> Option<Vec<Row>> {
        let timeline = self.timeline.as_ref()?;
        Some(
            timeline
                .rows
                .iter()
                .map(|(&(label, _), object)| Row {
                    label,
                    object: object.clone(),
                })
                .collect(),
        )
    }
}
