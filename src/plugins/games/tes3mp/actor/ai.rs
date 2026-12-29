use super::super::decode::handler;
use super::super::decode::{Decoder, Position};
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // BaseActorList::AI_ACTION determines the shape, including whether a
    // target flag exists. CANCEL (0) has no payload.
    let action = d.u32("ai_action")?;
    let mut value = json!({"ai_action": action});
    if action == 6 {
        // Wander
        value["distance"] = d.u32("distance")?.into();
        value["repeat"] = d.flag("repeat")?.into();
    }
    if matches!(action, 3 | 6) {
        value["duration"] = d.u32("duration")?.into();
    }
    if matches!(action, 3 | 5) {
        // Escort or travel
        value["destination"] = json!(d.record::<Position, 24>("destination", false)?);
    }
    if matches!(action, 1..=4) {
        value["has_target"] = d.flag("has_target")?.into();
        if value["has_target"] == true {
            value["target"] = d.field("target", Decoder::subject)?;
        }
    }
    Ok(value)
}));
