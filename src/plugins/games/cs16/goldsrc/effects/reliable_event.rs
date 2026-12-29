use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Reliable effects always contain event_t deltas. The optional delay is in centiseconds.
command_handler!(|d, s| {
    let index = d.number("index", 10)? as u16;
    let args = super::super::delta::read_delta(d, s, "event_t", "args")?;
    let mut row = json!({"index":index,"script":s.events.get(&index),"args":args});
    if let Some(id) = args.get("entindex").and_then(|v| v.as_u64()) {
        row["entity_id"] = json!(id);
        row["kind"] = json!(s.kind(id as u16));
    }
    if d.take(1)? != 0 {
        row["delay_cs"] = json!(d.number("delay_cs", 16)?);
    }
    Ok(row)
});
