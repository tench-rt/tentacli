use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The sound identifies a voice asset, not a chat line.
    Ok(json!({"sound": d.text("sound")?}))
});
