use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// Unlike ObjectMove, the XYZ angles are separate floats (radians).
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["rotation"] = d.field("rotation", |d| {
        Ok(json!({"x": d.float("x")?, "y": d.float("y")?, "z": d.float("z")?}))
    })?;
    Ok(item)
}));
