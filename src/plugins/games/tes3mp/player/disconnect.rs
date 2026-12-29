use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The subject GUID alone identifies the departed player.
    let _ = d;
    Ok(json!({"disconnected": true}))
});
