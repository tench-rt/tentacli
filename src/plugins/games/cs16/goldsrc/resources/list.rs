use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Server::ParseResourceList reads packed strings without byte alignment.
// Index namespaces depend on the resource type. Only t_model indexes
// correspond to entity_state_t.modelindex. No files are downloaded.
command_handler!(|d, s| {
    let count = d.number("count", 12)?;
    let mut entries = Vec::new();
    let mut models = std::collections::HashMap::new();
    let mut sounds = std::collections::HashMap::new();
    let mut events = std::collections::HashMap::new();
    for index in 0..count {
        let path = format!("resources/{index}");
        let resource_type = d.number(&format!("{path}/resource_type"), 4)?;
        let name = d.string(&format!("{path}/name"))?;
        let id = d.number(&format!("{path}/index"), 12)?;
        let bytes = d.number(&format!("{path}/size"), 24)?;
        let flags = d.number(&format!("{path}/flags"), 3)?;
        match resource_type {
            0 => {
                sounds.insert(id as u16, name.clone());
            }
            2 => {
                models.insert(id as u16, name.clone());
            }
            5 => {
                events.insert(id as u16, name.clone());
            }
            _ => {}
        }
        let mut row = json!({"resource_type":resource_type,"name":name,"index":id,"size":bytes,"flags":flags});
        // RES_CUSTOM carries an MD5 identifier. The reserved block can carry
        // consistency bounds for models, independently of the custom flag.
        if flags & 4 != 0 {
            row["digest"] = json!(d.raw(&format!("{path}/digest"), 16)?);
        }
        if d.take(1)? != 0 {
            row["reserved"] = json!(d.raw(&format!("{path}/reserved"), 32)?);
        }
        entries.push(row);
    }
    let mut checks = Vec::new();
    if d.take(1)? != 0 {
        while d.take(1)? != 0 {
            let relative = d.take(1)? != 0;
            let index = d.number(
                &format!("checks/{}/index", checks.len()),
                if relative { 5 } else { 10 },
            )?;
            checks.push(json!({"relative":relative,"index":index}));
        }
    }
    s.models = std::sync::Arc::new(models);
    s.sounds = std::sync::Arc::new(sounds);
    s.events = std::sync::Arc::new(events);
    s.response
        .send(format!("spawn {} {}", s.generation, s.spawn_crc));
    Ok(json!({"count":count,"resources":entries,"checks":checks}))
});
