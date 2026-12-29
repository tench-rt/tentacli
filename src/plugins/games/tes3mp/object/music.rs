use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// No cell or instance reference precedes the plain filename.
handler!(|d| batch(d, Layout::Media, |d| {
    Ok(json!({"file": d.text("file")?}))
}));
