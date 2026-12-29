use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // DedicatedPlayer::move uses the second ESM::Position for movement
    // and rotation input, independently of the absolute world transform.
    Ok(json!({
        "position": d.position("position")?,
        "direction": d.position("direction")?
    }))
});
