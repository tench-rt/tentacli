use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Low three bits select a mixer channel on the source entity.
command_handler!(|d, s| {
    let channel = d.number("channel", 3)?;
    let id = d.number("entity_id", 13)? as u16;
    Ok(json!({"channel":channel, "entity_id":id, "kind":s.kind(id)}))
});
