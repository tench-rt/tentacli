use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // Each actor in the source cell may move to a different destination.
    Ok(json!({
        "new_cell": d.cell("new_cell")?,
        "position": d.position("position")?,
        "direction": d.position("direction")?,
        "follower": d.flag("follower")?
    }))
}));
