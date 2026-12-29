use super::super::decode::Point;
use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// The three coordinates are one uncompressed world-space XYZ array.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["position"] = json!(d.record::<Point, 12>("position", false)?);
    Ok(item)
}));
