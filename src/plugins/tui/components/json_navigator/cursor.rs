use serde_json::Value;
use std::collections::HashMap;
use std::mem;

#[derive(Default)]
pub struct JsonCursor {
    pub origin: Value,
    pub formatted: String,
    pub state: State,
    pub spans: HashMap<String, ValueSpan>,
}

impl JsonCursor {
    pub fn set_json(&mut self, json_string: &str) -> anyhow::Result<()> {
        if json_string.trim().is_empty() {
            anyhow::bail!("JSON string is empty !");
        }

        let origin: Value = serde_json::from_str(json_string)?;

        let keys = match &origin {
            Value::Object(map) => NodeKeys::Object(map.keys().cloned().collect()),
            Value::Array(arr) => NodeKeys::Array(arr.len()),
            _ => anyhow::bail!("Primitive value cannot be used with this iterator !"),
        };

        self.origin = origin;
        self.state = State::new(keys)?;
        self.formatted.clear();
        self.spans.clear();
        format_value(
            &self.origin,
            0,
            &mut String::new(),
            &mut self.formatted,
            &mut self.spans,
        )?;

        Ok(())
    }

    pub fn current_path(&self) -> Option<String> {
        let index = self.state.current_index?;

        let mut path = self.state.path.clone();

        let segment = match &self.state.current_keys {
            NodeKeys::Object(keys) => keys.get(index)?.clone(),
            NodeKeys::Array(_) => index.to_string(),
            _ => return None,
        };

        path.push(segment);
        Some(path.join("/"))
    }

    pub fn current_span(&self) -> Option<ValueSpan> {
        let meta = self.current_metadata()?;
        let path = if meta.path.is_empty() {
            meta.key
        } else {
            format!("{}/{}", meta.path, meta.key)
        };

        self.spans.get(&path).copied()
    }

    pub fn step_forward(&mut self) -> Option<Metadata> {
        let next = match self.state.current_index {
            Some(i) if i < self.state.max_index => i + 1,
            Some(_) => return None,
            None => 0,
        };

        self.state.current_index = Some(next);
        self.current_metadata()
    }

    pub fn step_backward(&mut self) -> Option<Metadata> {
        let prev = match self.state.current_index {
            Some(i) if i > 0 => i - 1,
            Some(_) if !self.is_at_root() => {
                self.step_out();
                return self.current_metadata();
            }
            Some(_) => return None,
            None => self.state.max_index,
        };

        self.state.current_index = Some(prev);
        self.current_metadata()
    }

    pub fn step_down(&mut self) -> bool {
        if self.step_forward().is_some() {
            return true;
        }
        if self.is_at_root() {
            return false;
        }
        // Continue after the enclosing object or array. Keep the final field
        // selected if there is no later sibling at any level.
        let current = mem::take(&mut self.state);
        self.state.path.clone_from(&current.path);
        while !self.is_at_root() {
            self.step_out();
            if self.step_forward().is_some() {
                return true;
            }
        }
        self.state = current;
        false
    }

    pub fn select_root(&mut self, last: bool) {
        self.state.path.clear();
        self.update_state();
        self.state.current_index = Some(if last { self.state.max_index } else { 0 });
    }

    fn current_metadata(&self) -> Option<Metadata> {
        let index = self.state.current_index?;

        match &self.state.current_keys {
            NodeKeys::Object(keys) => Some(Metadata {
                key: keys.get(index)?.to_string(),
                path: self.state.path.join("/"),
            }),
            NodeKeys::Array(_) => Some(Metadata {
                key: index.to_string(),
                path: self.state.path.join("/"),
            }),
            _ => None,
        }
    }

    pub fn step_into(&mut self) {
        let index = match self.state.current_index {
            Some(i) => i,
            None => return,
        };

        let segment = match &self.state.current_keys {
            NodeKeys::Object(keys) => keys.get(index).cloned(),
            NodeKeys::Array(_) => Some(index.to_string()),
            _ => None,
        };

        let Some(segment) = segment else { return };

        let mut path = self.state.path.clone();
        path.push(segment);

        let ptr = format!("/{}", path.join("/"));
        let Some(value) = self.origin.pointer(&ptr) else {
            return;
        };

        if matches!(value, Value::Object(map) if !map.is_empty())
            || matches!(value, Value::Array(array) if !array.is_empty())
        {
            self.state.extend_path();
            self.update_state();
        }
    }

    pub fn seek(&mut self, path: &str) {
        if !self.spans.contains_key(path) {
            return;
        }
        self.state.path = path.split('/').map(str::to_owned).collect();
        self.step_out();
    }

    pub fn step_out(&mut self) {
        let Some(last) = self.state.path.pop() else {
            return;
        };

        self.update_state();

        let idx = match &self.state.current_keys {
            NodeKeys::Object(keys) => keys.iter().position(|k| k == &last),
            NodeKeys::Array(_) => last.parse::<usize>().ok(),
            _ => None,
        };

        self.state.current_index = idx;
    }

    fn update_state(&mut self) {
        let keys = self.get_keys();
        if keys != NodeKeys::None {
            self.state.update_state(keys);
        }
    }

    fn get_keys(&self) -> NodeKeys {
        let joined = self.state.path.join("/");

        let current_node = if joined.is_empty() {
            Some(&self.origin)
        } else {
            let ptr = format!("/{}", joined);
            self.origin.pointer(&ptr)
        };

        match current_node {
            Some(Value::Object(map)) => NodeKeys::Object(map.keys().cloned().collect()),
            Some(Value::Array(arr)) => NodeKeys::Array(arr.len()),
            _ => NodeKeys::None,
        }
    }

    pub fn reset(&mut self) {
        self.origin = Value::Null;
        self.formatted.clear();
        self.state = State::default();
        self.spans.clear();
    }

    pub fn is_at_root(&self) -> bool {
        self.state.path.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Metadata {
    pub key: String,
    pub path: String,
}

#[derive(Default, Debug)]
pub struct State {
    path: Vec<String>,
    current_keys: NodeKeys,
    current_index: Option<usize>,
    max_index: usize,
}

impl State {
    pub fn path_len(&self) -> usize {
        self.path.len()
    }

    fn apply_keys(&mut self, keys: NodeKeys) -> anyhow::Result<()> {
        let max_index = match &keys {
            NodeKeys::Object(map) if !map.is_empty() => map.len() - 1,
            NodeKeys::Array(len) if *len > 0 => len - 1,
            _ => anyhow::bail!("Empty or primitive value cannot be navigated"),
        };

        self.current_keys = keys;
        self.max_index = max_index;
        self.current_index = None;

        Ok(())
    }

    fn new(keys: NodeKeys) -> anyhow::Result<Self> {
        let mut state = Self::default();
        state.apply_keys(keys)?;
        Ok(state)
    }

    fn update_state(&mut self, keys: NodeKeys) {
        let _ = self.apply_keys(keys);
    }

    pub fn extend_path(&mut self) {
        let Some(index) = mem::take(&mut self.current_index) else {
            return;
        };

        match &self.current_keys {
            NodeKeys::Object(current_keys) => {
                if let Some(key) = current_keys.get(index) {
                    self.path.push(key.to_string());
                }
            }
            NodeKeys::Array(_) => {
                self.path.push(index.to_string());
            }
            _ => {}
        }
    }
}

#[derive(Default, PartialEq, Debug)]
enum NodeKeys {
    #[default]
    None,
    Object(Vec<String>),
    Array(usize),
}

#[derive(Debug, Clone, Copy)]
pub struct ValueSpan {
    pub offset: usize,
    pub size: usize,
}

// Track byte offsets as we write. Re-parsing every subtree to find its end
// can block the UI for several frames on a large world update.
fn format_value(
    value: &Value,
    depth: usize,
    path: &mut String,
    out: &mut String,
    spans: &mut HashMap<String, ValueSpan>,
) -> serde_json::Result<()> {
    let offset = out.len();
    let prefix = path.len();
    match value {
        Value::Object(map) if !map.is_empty() => {
            out.push('{');
            for (index, (key, child)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                out.push_str(&serde_json::to_string(key)?);
                out.push_str(": ");
                if depth > 0 {
                    path.push('/');
                }
                path.push_str(key);
                format_value(child, depth + 1, path, out, spans)?;
                path.truncate(prefix);
            }
            newline(out, depth);
            out.push('}');
        }
        Value::Array(values) if !values.is_empty() => {
            let per_line = if values.iter().all(|v| v.is_number() || v.is_boolean()) {
                8
            } else {
                1
            };
            out.push('[');
            for (index, child) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if index % per_line == 0 {
                    newline(out, depth + 1);
                } else {
                    out.push(' ');
                }
                if depth > 0 {
                    path.push('/');
                }
                path.push_str(&index.to_string());
                format_value(child, depth + 1, path, out, spans)?;
                path.truncate(prefix);
            }
            newline(out, depth);
            out.push(']');
        }
        _ => out.push_str(&serde_json::to_string(value)?),
    }
    spans.insert(
        path.clone(),
        ValueSpan {
            offset,
            size: out.len() - offset,
        },
    );
    Ok(())
}

fn newline(out: &mut String, depth: usize) {
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', depth * 2));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"
    {
        "field1": 10,
        "field2": [1, 2, 3],
        "field3": {
            "nested": true
        }
    }
    "#;

    fn make_cursor() -> JsonCursor {
        let mut cursor = JsonCursor::default();
        cursor.set_json(SAMPLE_JSON).unwrap();
        cursor
    }

    #[test]
    fn set_json_rejects_empty_string() {
        let mut cursor = JsonCursor::default();
        let err = cursor.set_json("").unwrap_err();
        assert!(
            err.to_string().contains("empty"),
            "expected empty JSON error, got: {err}"
        );
    }

    #[test]
    fn set_json_rejects_primitive_root() {
        let mut cursor = JsonCursor::default();
        let err = cursor.set_json("true").unwrap_err();
        assert!(
            err.to_string().contains("Primitive"),
            "expected primitive root error, got: {err}"
        );
    }

    #[test]
    fn forward_and_backward_navigation_on_root() {
        let mut cursor = make_cursor();

        let first = cursor.step_forward().unwrap();
        let second = cursor.step_forward().unwrap();
        let back = cursor.step_backward().unwrap();

        assert_eq!(first.key, back.key);
        assert_ne!(first.key, second.key);
    }

    #[test]
    fn current_path_on_object_root() {
        let mut cursor = make_cursor();

        cursor.step_forward();
        let path = cursor.current_path().unwrap();

        // root-level key should be just the key name
        assert!(
            path == "field1" || path == "field2" || path == "field3",
            "unexpected path: {path}"
        );
    }

    #[test]
    fn step_into_and_out_of_object() {
        let mut cursor = make_cursor();

        // move to "field3"
        loop {
            let meta = cursor.step_forward().unwrap();
            if meta.key == "field3" {
                break;
            }
        }

        // step into { "nested": true }
        cursor.step_into();

        let meta = cursor.step_forward().unwrap();
        assert_eq!(meta.key, "nested");
        assert_eq!(cursor.current_path().unwrap(), "field3/nested");

        // step back out
        cursor.step_out();
        let path = cursor.current_path().unwrap();
        assert_eq!(path, "field3");
    }

    #[test]
    fn spans_are_built_for_root_and_nested_values() {
        let cursor = make_cursor();

        // root span must exist
        let root_span = cursor.spans.get("").copied();
        assert!(root_span.is_some(), "root span missing");

        // nested span must exist
        let nested_span = cursor.spans.get("field3/nested").copied();
        assert!(nested_span.is_some(), "nested span missing");

        let span = nested_span.unwrap();
        assert!(span.size > 0, "span size must be non-zero");
    }

    #[test]
    fn spans_match_formatted_bytes_across_wrapped_arrays_and_escaped_strings() {
        let mut cursor = JsonCursor::default();
        let input = r#"{"é\"x":[{"label":"猫\n\"hi\"","flags":[1,2,3,4,5,6,7,8,true,false]}],"empty":[{},[]]}"#;
        cursor.set_json(input).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&cursor.formatted).unwrap(),
            cursor.origin
        );
        assert!(cursor.formatted.contains("7, 8,\n        true, false"));
        for (path, expected) in [
            ("é\"x/0/label", r#""猫\n\"hi\"""#),
            ("é\"x/0/flags/8", "true"),
            ("empty/0", "{}"),
            ("empty/1", "[]"),
        ] {
            let span = cursor.spans[path];
            assert_eq!(
                &cursor.formatted[span.offset..span.offset + span.size],
                expected
            );
        }
        cursor.set_json(r#"{"value":0}"#).unwrap();
        assert_eq!(cursor.spans.len(), 2);
    }

    #[test]
    fn reset_clears_state() {
        let mut cursor = make_cursor();
        cursor.reset();

        assert!(cursor.origin.is_null());
        assert!(cursor.spans.is_empty());
        assert!(cursor.state.current_index.is_none());
        assert!(cursor.state.path.is_empty());
    }
}
