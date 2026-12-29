use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The last bit selects actor collision for placed objects. Then the
    // server lists base IDs for which collision must be enforced.
    let mut value = json!({
        "players": d.flag("players")?,
        "actors_collide": d.flag("actors_collide")?,
        "placed_objects": d.flag("placed_objects")?,
        "use_actor_collision": d.flag("use_actor_collision")?
    });
    let count = d.count()?;
    value["count"] = count.into();
    value["enforced"] = json!(d.array("enforced", count, |d, _| Ok(
        json!({"ref_id": d.string("ref_id")?})
    ))?);
    Ok(value)
});
