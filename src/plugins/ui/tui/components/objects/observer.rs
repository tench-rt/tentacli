use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::Exclusions;
use super::Key;
use crate::client::{Activity, ActivityTransition, CtxMap, ObjectSource, ServerLabel};
use crate::plugins::ui::tui::components::log_viewer::{ObjectTrace, TimeRange};

// Bound both the backlog between TUI frames and the scrollback per pin.
const PENDING: usize = 64;
pub(super) const HISTORY: usize = 256;

struct Sample {
    at: Instant,
    time: DateTime<Utc>,
    value: Option<Arc<Value>>,
}

#[derive(Default)]
struct Feed {
    last: Option<Arc<Value>>,
    pending: VecDeque<Sample>,
    dropped: usize,
}

impl Feed {
    fn push(&mut self, value: Option<Value>, time: DateTime<Utc>) {
        if self.last.as_deref() == value.as_ref() {
            return;
        }
        self.last = value.map(Arc::new);
        if self.pending.len() == PENDING {
            self.pending.pop_front();
            self.dropped += 1;
        }
        self.pending.push_back(Sample {
            at: Instant::now(),
            time,
            value: self.last.clone(),
        });
    }
}

pub struct Field {
    pub path: String,
    pub value: String,
    pub changed: Option<Instant>,
}

#[derive(Default)]
pub struct Change {
    pub time: String,
    pub action: &'static str,
    pub path: String,
    pub text: String,
    pub transition: ActivityTransition,
    pub children: Vec<Change>,
    pub expanded: bool,
}

impl Change {
    fn field(time: &str, path: String, text: String) -> Self {
        Self {
            time: time.into(),
            action: "Changed",
            path,
            text,
            ..Self::default()
        }
    }

    fn matches(&self, path: &str) -> Option<&Self> {
        if self.path == path {
            Some(self)
        } else {
            self.children.iter().find(|child| child.path == path)
        }
    }
}

pub struct Pin {
    pub key: Key,
    pub temporary: bool,
    pub kind: String,
    pub name: String,
    pub visible: bool,
    pub fields: Vec<Field>,
    pub history: VecDeque<Change>,
    events: Option<VecDeque<Change>>,
    originals: VecDeque<(String, Activity)>,
    pub show_events: bool,
    pub history_scroll: usize,
    pub field_filter: Option<String>,
    history_size: usize,
    feed: Arc<Mutex<Feed>>,
    // Keep consuming live updates while displaying a historical pin.
    live: Option<Box<Pin>>,
}

impl Pin {
    pub fn new(
        key: Key,
        kind: &str,
        name: String,
        state: Option<Value>,
        temporary: bool,
        show_events: bool,
    ) -> Self {
        let mut pin = Self::empty(key, kind, name, temporary, show_events);
        pin.feed.lock().unwrap().push(state, Utc::now());
        pin.drain();
        if !pin.visible {
            let time = Local::now().format("%H:%M:%S%.3f").to_string();
            pin.log(&time, "Pinned", "", "Waiting for object".into());
        }
        pin
    }

    fn empty(key: Key, kind: &str, name: String, temporary: bool, show_events: bool) -> Self {
        Self {
            key,
            temporary,
            kind: kind.into(),
            name,
            visible: false,
            fields: Vec::new(),
            history: VecDeque::new(),
            events: show_events.then(VecDeque::new),
            originals: VecDeque::new(),
            show_events,
            history_scroll: 0,
            field_filter: None,
            history_size: 0,
            feed: Arc::default(),
            live: None,
        }
    }

    pub fn live(&mut self) -> &mut Pin {
        match self.live {
            Some(ref mut live) => live,
            None => self,
        }
    }

    pub fn restore(&mut self) {
        if let Some(live) = self.live.take() {
            *self = *live;
        }
    }

    pub fn historical(
        &mut self,
        range: TimeRange,
        row: Option<&crate::client::ObjectRow>,
        trace: ObjectTrace,
        rules: &Exclusions,
    ) {
        let mut view = Self::empty(
            self.key,
            row.map_or("Unknown", |r| r.kind),
            row.map(|r| r.name.clone()).unwrap_or_default(),
            self.temporary,
            self.events.is_some(),
        );
        view.show_events = self.show_events;
        for (ms, fields) in trace.samples.into_iter().rev() {
            let value = serde_json::from_slice::<Value>(&fields).ok().map(Arc::new);
            if value.is_none() && !view.visible {
                continue;
            }
            let Some(time) = DateTime::from_timestamp_millis(ms) else {
                continue;
            };
            let stamp = time
                .with_timezone(&Local)
                .format("%H:%M:%S%.3f")
                .to_string();
            let first = value.is_some() && view.fields.is_empty() && view.history.is_empty();
            view.apply(
                Sample {
                    at: Instant::now(),
                    time,
                    value,
                },
                &stamp,
            );
            // A baseline provides field values, not an event at the time of pinning.
            if first || !range.contains(ms) {
                view.history.clear();
                view.history_size = 0;
            }
        }
        for field in &mut view.fields {
            field.changed = None;
        }
        for (ms, event) in trace.events.into_iter().rev() {
            if let Some(time) = DateTime::<Utc>::from_timestamp_millis(ms) {
                view.record(
                    &time
                        .with_timezone(&Local)
                        .format("%H:%M:%S%.3f")
                        .to_string(),
                    &event,
                    rules,
                );
            }
        }
        if self.live.is_some() {
            view.field_filter = self.field_filter.take();
            view.history_scroll = self.history_scroll;
        }
        let previous = std::mem::replace(self, view);
        self.live = Some(match previous.live {
            Some(live) => live,
            None => Box::new(previous),
        });
    }

    // The context lock covers only the lookup and enqueue. The TUI computes
    // field changes and formats history after releasing the queue lock.
    pub fn capture(&self, source: ObjectSource) -> impl Fn(ServerLabel, &CtxMap) + use<> {
        let (label, id) = self.key;
        let feed = self.live.as_deref().unwrap_or(self).feed.clone();
        move |updated, ctx| {
            if label == updated {
                let state = (source.inspect)(ctx, id);
                #[cfg(feature = "replay")]
                let time = ctx
                    .get::<crate::plugins::utils::replay::ReplayTime>()
                    .and_then(|time| DateTime::from_timestamp_millis(time.0))
                    .unwrap_or_else(Utc::now);
                #[cfg(not(feature = "replay"))]
                let time = Utc::now();
                feed.lock().unwrap().push(state, time);
            }
        }
    }

    pub fn drain(&mut self) {
        let (mut samples, dropped) = {
            let mut feed = self.feed.lock().unwrap();
            if feed.pending.is_empty() {
                return;
            }
            (
                std::mem::take(&mut feed.pending),
                std::mem::take(&mut feed.dropped),
            )
        };
        let mut skipped = dropped;
        while let Some(sample) = samples.pop_front() {
            let time = sample
                .time
                .with_timezone(&Local)
                .format("%H:%M:%S%.3f")
                .to_string();
            if skipped > 0 {
                self.log(&time, "Gap", "", format!("{skipped} snapshots skipped"));
                skipped = 0;
            }
            self.apply(sample, &time);
        }
    }

    fn apply(&mut self, sample: Sample, time: &str) {
        let Sample { at, value, .. } = sample;
        let Some(value) = value else {
            self.visible = false;
            self.log(time, "Removed", "", "Left view".into());
            return;
        };
        if let Some(name) = value.get("name").and_then(Value::as_str) {
            self.name = name.to_string();
        } else if !self.visible && !self.history.is_empty() {
            self.name.clear();
        }
        if let Some(kind) = value.get("object_type").and_then(Value::as_str) {
            self.kind = kind.into();
        }
        let mut fields = Vec::new();
        flatten(&value, "", &mut fields);
        if !self.visible {
            let action = if self.history.is_empty() {
                "Pinned"
            } else if self.fields.is_empty() {
                "Appeared"
            } else {
                "Returned"
            };
            self.log(time, action, "", self.name.clone());
        } else {
            let mut old: HashMap<_, _> = std::mem::take(&mut self.fields)
                .into_iter()
                .map(|f| (f.path, (f.value, f.changed)))
                .collect();
            // A sample is one update. Distinct packets can share a timestamp.
            let mut changes = Vec::new();
            for field in &mut fields {
                let previous = old.remove(&field.path);
                if let Some((value, changed)) = &previous
                    && *value == field.value
                {
                    field.changed = *changed;
                    continue;
                }
                field.changed = Some(at);
                let before = previous.as_ref().map_or("—", |(s, _)| s.as_str());
                changes.push(Change::field(
                    time,
                    field.path.clone(),
                    format!("{before} → {}", field.value),
                ));
            }
            for (path, (value, _)) in old {
                changes.push(Change::field(time, path, format!("{value} → —")));
            }
            match changes.len() {
                0 => (),
                1 => self.push(false, changes.pop().unwrap()),
                _ => {
                    let text = changes
                        .iter()
                        .map(|c| c.path.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.push(
                        false,
                        Change {
                            time: time.into(),
                            action: "Changed",
                            text,
                            children: changes,
                            ..Change::default()
                        },
                    );
                }
            }
        }
        self.fields = fields;
        self.visible = true;
    }

    pub fn entries(&self) -> &VecDeque<Change> {
        if self.show_events
            && let Some(entries) = &self.events
        {
            return entries;
        }
        &self.history
    }

    pub fn rows(&self) -> impl Iterator<Item = (&Change, bool)> {
        self.entries().iter().flat_map(|entry| {
            let filter = self.field_filter.as_deref();
            let line = match filter {
                Some(path) => entry.matches(path),
                None => Some(entry),
            };
            let expanded = entry.expanded && filter.is_none();
            line.into_iter().map(|c| (c, false)).chain(
                entry
                    .children
                    .iter()
                    .take(if expanded { usize::MAX } else { 0 })
                    .map(|c| (c, true)),
            )
        })
    }

    pub fn toggle_group(&mut self) {
        if self.show_events || self.field_filter.is_some() {
            return;
        }
        let mut start = 0;
        for entry in &mut self.history {
            let end = start
                + if entry.expanded {
                    entry.children.len()
                } else {
                    0
                };
            if self.history_scroll <= end {
                if !entry.children.is_empty() {
                    entry.expanded = !entry.expanded;
                    self.history_scroll = start;
                }
                break;
            }
            start = end + 1;
        }
    }

    pub fn filter_field(&mut self, field: Option<usize>) -> bool {
        let path = match field {
            Some(i) => self.fields.get(i).map(|field| field.path.clone()),
            None if self.field_filter.is_some() => None,
            None => self
                .rows()
                .nth(self.history_scroll)
                .and_then(|(c, _)| (!c.path.is_empty()).then(|| c.path.clone())),
        };
        if self.field_filter.is_none() && path.is_none() {
            return false;
        }
        self.field_filter = path.filter(|p| Some(p) != self.field_filter.as_ref());
        self.show_events = false;
        self.history_scroll = 0;
        true
    }

    pub fn toggle_history(&mut self) -> bool {
        if self.events.is_some() {
            self.show_events = !self.show_events;
            self.field_filter = None;
            self.history_scroll = 0;
            return true;
        }
        false
    }

    pub fn history_hint(&self) -> &'static str {
        if self.show_events {
            "Raw changes"
        } else if self.events.is_some() {
            "Events"
        } else {
            ""
        }
    }

    fn event(time: &str, event: &Activity) -> Change {
        Change {
            time: time.into(),
            action: event.kind,
            path: String::new(),
            text: event.text.clone(),
            transition: event.transition,
            ..Change::default()
        }
    }

    pub fn record(&mut self, time: &str, event: &Activity, rules: &Exclusions) {
        // Keep only this pin's recent originals. Refiltering a pin should never
        // read a day of packet history, even if its packets have been paged out.
        if self.originals.len() == HISTORY {
            self.originals.pop_back();
        }
        self.originals.push_front((time.into(), event.clone()));
        if let Some(event) = rules.visible_event(self.key.0, event)
            && event.objects.contains(&self.key.1)
        {
            self.push(true, Self::event(time, event));
        }
    }

    pub fn refilter(&mut self, rules: &Exclusions) {
        let Some(entries) = &mut self.events else {
            return;
        };
        entries.clear();
        entries.extend(self.originals.iter().filter_map(|(time, event)| {
            let event = rules.visible_event(self.key.0, event)?;
            event
                .objects
                .contains(&self.key.1)
                .then(|| Self::event(time, event))
        }));
        if self.show_events {
            self.history_scroll = 0;
        }
    }

    fn log(&mut self, time: &str, action: &'static str, path: &str, text: String) {
        self.push(
            false,
            Change {
                time: time.into(),
                action,
                path: path.into(),
                text,
                ..Change::default()
            },
        );
    }

    fn push(&mut self, event: bool, change: Change) {
        // Keep the selected row anchored when earlier updates queue up.
        if event == self.show_events
            && self.history_scroll > 0
            && self
                .field_filter
                .as_ref()
                .is_none_or(|path| change.matches(path).is_some())
        {
            self.history_scroll += 1;
        }
        if event {
            let Some(entries) = self.events.as_mut() else {
                return;
            };
            if entries.len() == HISTORY {
                entries.pop_back();
            }
            entries.push_front(change);
        } else {
            // Evict entire updates. Keep the latest intact even if it alone
            // exceeds the local field-change budget.
            self.history_size += change.children.len().max(1);
            while self.history_size > HISTORY
                && let Some(old) = self.history.pop_back()
            {
                self.history_size -= old.children.len().max(1);
            }
            self.history.push_front(change);
        }
    }
}

fn flatten(value: &Value, path: &str, fields: &mut Vec<Field>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                flatten(child, &path, fields);
            }
        }
        Value::Array(values) => {
            for (i, child) in values.iter().enumerate() {
                flatten(child, &format!("{path}[{i}]"), fields);
            }
        }
        Value::Null => {}
        _ => fields.push(Field {
            path: path.into(),
            value: display_value(value),
            changed: None,
        }),
    }
}

fn display_value(value: &Value) -> String {
    // JSON widens f32 to f64. Show the shortest round-trip form of the
    // original float without rounding GUIDs or higher-precision values.
    if value.is_f64()
        && let Some(number) = value.as_f64()
        && f64::from(number as f32) == number
    {
        return format!("{:?}", number as f32);
    }
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}
