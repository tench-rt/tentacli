use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Dialogue topic IDs learned by this player.

    let count = d.count()?;
    let entries = d.array("topics", count, |d, _| {
        d.string("id").map(|id| json!({"id": id}))
    })?;
    Ok(json!({"count": count, "topics": entries}))
});
