use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::Exclusions;
use super::Key;
use crate::client::{Activity, ActivityTransition, CtxMap, ObjectSource, ServerLabel};

// Bound both the backlog between TUI frames and the scrollback per pin.
const PENDING: usize = 64;
const HISTORY: usize = 256;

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

pub struct Change {
    pub time: String,
    pub action: &'static str,
    pub path: String,
    pub text: String,
    pub transition: ActivityTransition,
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
    feed: Arc<Mutex<Feed>>,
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
        let mut feed = Feed::default();
        feed.push(state, Utc::now());
        let mut pin = Self {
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
            feed: Arc::new(Mutex::new(feed)),
        };
        pin.drain();
        if !pin.visible {
            let time = Local::now().format("%H:%M:%S%.3f").to_string();
            pin.log(&time, "Pinned", "", "Waiting for object".into());
        }
        pin
    }

    // The context lock covers only the lookup and enqueue. The TUI computes
    // field changes and formats history after releasing the queue lock.
    pub fn capture(&self, source: ObjectSource) -> impl Fn(ServerLabel, &CtxMap) + use<> {
        let (label, id) = self.key;
        let feed = self.feed.clone();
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
                self.log(
                    time,
                    "Changed",
                    &field.path,
                    format!("{before} → {}", field.value),
                );
            }
            for (path, (value, _)) in old {
                self.log(time, "Changed", &path, format!("{value} → —"));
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

    pub fn toggle_history(&mut self) -> bool {
        if self.events.is_some() {
            self.show_events = !self.show_events;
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
                transition: ActivityTransition::Other,
            },
        );
    }

    fn push(&mut self, event: bool, change: Change) {
        let history = if event {
            let Some(entries) = self.events.as_mut() else {
                return;
            };
            entries
        } else {
            &mut self.history
        };
        // Keep the same entry in view when reading older history.
        if event == self.show_events && self.history_scroll > 0 {
            self.history_scroll = (self.history_scroll + 1).min(HISTORY - 1);
        }
        if history.len() == HISTORY {
            history.pop_back();
        }
        history.push_front(change);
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
