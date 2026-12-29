use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

// PacketActorTest has the standard reference pairs and no per-actor body.
handler!(|d| batch(d, |_| Ok(json!({}))));
