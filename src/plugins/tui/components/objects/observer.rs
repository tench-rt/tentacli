use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::Key;
use crate::client::{CtxMap, ObjectSource, ServerLabel};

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
    fn push(&mut self, value: Option<Value>) {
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
            time: Utc::now(),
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
}

pub struct Pin {
    pub key: Key,
    pub temporary: bool,
    pub kind: String,
    pub name: String,
    pub visible: bool,
    pub fields: Vec<Field>,
    pub history: VecDeque<Change>,
    pub history_scroll: usize,
    feed: Arc<Mutex<Feed>>,
}

impl Pin {
    pub fn new(key: Key, kind: &str, name: String, state: Option<Value>, temporary: bool) -> Self {
        let mut feed = Feed::default();
        feed.push(state);
        let mut pin = Self {
            key,
            temporary,
            kind: kind.into(),
            name,
            visible: false,
            fields: Vec::new(),
            history: VecDeque::new(),
            history_scroll: 0,
            feed: Arc::new(Mutex::new(feed)),
        };
        pin.drain();
        if !pin.visible {
            let time = Local::now().format("%H:%M:%S").to_string();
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
                feed.lock().unwrap().push(state);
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
                .format("%H:%M:%S")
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

    fn log(&mut self, time: &str, action: &'static str, path: &str, text: String) {
        // Keep the same entry in view when reading older history.
        if self.history_scroll > 0 {
            self.history_scroll = (self.history_scroll + 1).min(HISTORY - 1);
        }
        if self.history.len() == HISTORY {
            self.history.pop_back();
        }
        self.history.push_front(Change {
            time: time.into(),
            action,
            path: path.into(),
            text,
        });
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
