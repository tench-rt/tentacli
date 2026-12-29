use super::super::decode::Point;
use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // PacketPlayerMomentum transmits only the three components, without rotation.
    Ok(json!({"momentum": d.record::<Point, 12>("momentum", true)?}))
});
