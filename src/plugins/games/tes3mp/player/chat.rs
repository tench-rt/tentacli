use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // PacketChatMessage carries a plain length-prefixed RakString, including
    // the server's inline #RRGGBB formatting when present.
    Ok(json!({"message": d.text("message")?}))
});
