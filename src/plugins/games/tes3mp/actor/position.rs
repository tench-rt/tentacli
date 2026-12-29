use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // Both absolute pose and movement direction use compressed ESM positions.
    Ok(json!({
        "position": d.position("position")?,
        "direction": d.position("direction")?
    }))
}));
