use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// SV_PlaybackReliableEvent uses a different layout. In this list
// packet_index selects a row in the current snapshot, not an edict ID.
command_handler!(|d, s| {
    let count = d.number("count", 5)?;
    let mut events = Vec::new();
    for i in 0..count {
        let path = format!("events/{i}");
        let index = d.number(&format!("{path}/index"), 10)? as u16;
        let mut event = json!({"index":index, "script":s.events.get(&index)});
        let mut entity = None;
        if d.take(1)? != 0 {
            let slot = d.number(&format!("{path}/packet_index"), 11)? as usize;
            event["packet_index"] = json!(slot);
            entity = s
                .frames
                .back()
                .and_then(|frame| frame.entities.keys().nth(slot).copied());
            if d.take(1)? != 0 {
                let args =
                    super::super::delta::read_delta(d, s, "event_t", &format!("{path}/args"))?;
                if let Some(id) = args.get("entindex").and_then(|v| v.as_u64()) {
                    entity = Some(id as u16);
                }
                event["args"] = serde_json::Value::Object(args);
            }
        }
        if let Some(id) = entity {
            event["entity_id"] = json!(id);
            s.identify(id, &mut event);
            if id != 0 {
                event["name"] = json!(s.name(id));
            }
        }
        if d.take(1)? != 0 {
            event["delay_cs"] = json!(d.number(&format!("{path}/delay_cs"), 16)?);
        }
        events.push(event);
    }
    Ok(json!({"count":count,"events":events}))
});
