use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// Video filenames are compressed, followed by a skippable bit.
handler!(|d| batch(d, Layout::Media, |d| {
    Ok(json!({"file": d.string("file")?, "skippable": d.flag("skippable")?}))
}));
