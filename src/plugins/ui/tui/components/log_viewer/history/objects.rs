//! Reconstruct one time window without consulting the current game context.
use super::{Activity, ActivityLog, History, ObjectRow, ServerLabel, Storage, TimeRange};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};

type Key = (ServerLabel, u64);

pub struct ObjectHistory {
    pages: Vec<(usize, TimeRange, Storage)>,
    labels: Vec<ServerLabel>,
    kinds: Vec<&'static str>,
    sessions: BTreeMap<ServerLabel, BTreeSet<usize>>,
    range: TimeRange,
    decoder: ActivityLog,
}

#[derive(Default)]
pub struct ObjectWindow {
    pub rows: BTreeMap<Key, ObjectRow>,
    pub traces: BTreeMap<Key, ObjectTrace>,
}

#[derive(Default)]
pub struct ObjectTrace {
    // Collected newest first. An empty field buffer means the object left view.
    pub samples: Vec<(i64, Vec<u8>)>,
    pub events: Vec<(i64, Activity)>,
}

impl History {
    pub(in crate::plugins::ui::tui::components::log_viewer) fn object_history(
        &self,
        range: TimeRange,
        decoder: ActivityLog,
    ) -> ObjectHistory {
        ObjectHistory {
            pages: self
                .pages
                .iter()
                .filter(|page| page.times.start <= range.end)
                .map(|page| (page.first, page.times, page.storage.clone()))
                .collect(),
            labels: self.labels.clone(),
            kinds: self.kinds.clone(),
            sessions: self.sessions.clone(),
            range,
            decoder,
        }
    }
}

impl ObjectHistory {
    pub fn collect(
        self,
        pins: &BTreeSet<Key>,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<ObjectWindow> {
        let mut window = ObjectWindow::default();
        let mut missing = BTreeSet::new();
        let mut baseline = BTreeSet::new();
        let mut sessions = BTreeMap::new();
        let mut ids = Vec::new();
        for (first, times, storage) in self.pages.into_iter().rev() {
            if cancelled() {
                break;
            }
            // Earlier packets can supply the last state before a removal or
            // the first diff of a pin, but never add objects to this window.
            if times.end < self.range.start && baseline.is_empty() {
                if missing.is_empty() {
                    continue;
                }
                if let Storage::Cold(part) = &storage
                    && !part.has_state(&self.labels, &missing)?
                {
                    continue;
                }
            }
            let page = match storage {
                Storage::Hot(page) => page,
                Storage::Cold(part) => part.load(&self.labels, &self.decoder)?.into(),
            };
            for (index, row) in page.rows.iter().enumerate().rev() {
                let ms = row.timestamp;
                if ms > self.range.end {
                    continue;
                }
                let inside = self.range.contains(ms);
                if !inside && missing.is_empty() && baseline.is_empty() {
                    continue;
                }
                ids.clear();
                ids.extend_from_slice(&row.ids);
                for event in &row.events {
                    ids.extend_from_slice(&event.objects);
                }
                ids.sort_unstable();
                ids.dedup();
                let session = self
                    .sessions
                    .get(row.label)
                    .and_then(|starts| starts.range(..=first + index).next_back())
                    .copied()
                    .unwrap_or_default();
                for &id in &ids {
                    let key = (row.label, id);
                    if inside && !sessions.contains_key(&key) {
                        sessions.insert(key, session);
                        missing.insert(key);
                        if pins.contains(&key) {
                            baseline.insert(key);
                        }
                    }
                    // IDs (notably OA entity slots) can be reused after a reconnect.
                    if sessions.get(&key) != Some(&session) {
                        continue;
                    }
                    let trace = pins.contains(&key)
                        && (inside || baseline.remove(&key) || missing.contains(&key));
                    if !missing.contains(&key) && !trace {
                        continue;
                    }
                    let state = row
                        .states
                        .binary_search_by_key(&id, |s| s.id)
                        .ok()
                        .map(|i| &row.states[i]);
                    if let Some(state) = state
                        && missing.remove(&key)
                    {
                        window.rows.insert(
                            key,
                            ObjectRow {
                                id,
                                name: state.name.clone(),
                                kind: self.kinds.get(state.kind).copied().unwrap_or("Unknown"),
                                position: state.position,
                            },
                        );
                    }
                    if trace {
                        let trace = window.traces.entry(key).or_default();
                        let fields = state.map_or(&[][..], |s| s.fields.as_slice());
                        if let Some((at, previous)) = trace.samples.last_mut()
                            && previous == fields
                        {
                            *at = ms;
                        } else if trace.samples.len() <= limit {
                            trace.samples.push((ms, fields.to_vec()));
                        }
                        if inside {
                            trace.events.extend(
                                row.events
                                    .iter()
                                    .rev()
                                    .filter(|event| event.objects.contains(&id))
                                    .take(limit.saturating_sub(trace.events.len()))
                                    .map(|event| (ms, event.clone())),
                            );
                        }
                    }
                }
            }
        }
        // Some packets refer to IDs that have never been visible in this capture.
        for key in missing {
            window.rows.insert(
                key,
                ObjectRow {
                    id: key.1,
                    kind: "Unknown",
                    name: String::new(),
                    position: None,
                },
            );
        }
        Ok(window)
    }
}
