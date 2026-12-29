use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // This is a sound filename from the client data directory, not chat.
    Ok(json!({"sound": d.text("sound")?}))
}));
