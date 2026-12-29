use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use serde_json::json;

// World::ParseBaseline reserves 0xffff as the end tag. Baselines describe
// initial field values, not the set of entities currently in view.
command_handler!(|d, s| {
    use super::super::{delta::read_delta, state::Entities};
    use std::sync::Arc;
    let mut baselines = Entities::new();
    let mut entries = Vec::new();
    while d.peek(16)? != 0xffff {
        let path = format!("baselines/{}", entries.len());
        let id = d.number(&format!("{path}/entity_id"), 11)? as u16;
        let flags = d.number(&format!("{path}/entity_type"), 2)?;
        // ENTITY_BEAM selects the custom entity encoder, even at a player index.
        let table = super::types::table(s, id, flags & 2 != 0);
        let fields = read_delta(d, s, table, &format!("{path}/fields"))?;
        let mut row = json!({"entity_id":id,"entity_type":flags,"fields":fields});
        s.describe_entity(id, Some(&fields), &mut row);
        entries.push(row);
        ensure!(
            baselines.insert(id, Arc::new(fields)).is_none(),
            "Repeated baseline {id}"
        );
    }
    d.take(16)?;
    let count = d.number("instance_count", 6)?;
    let mut instances = Vec::new();
    let mut values = Vec::new();
    for index in 0..count {
        let fields = read_delta(d, s, "entity_state_t", &format!("instances/{index}"))?;
        values.push(json!(fields));
        instances.push(Arc::new(fields));
    }
    s.baselines = Arc::new(baselines);
    s.instanced = Arc::new(instances);
    s.frames.clear();
    s.client_frames.clear();
    s.want_full = true;
    Ok(json!({"baselines":entries,"instance_count":count,"instances":values}))
});
