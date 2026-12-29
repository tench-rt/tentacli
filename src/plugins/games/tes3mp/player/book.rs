use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Book IDs read by this player, with no associated item instances.

    let count = d.count()?;
    let entries = d.array("books", count, |d, _| {
        d.string("id").map(|id| json!({"id": id}))
    })?;
    Ok(json!({"count": count, "books": entries}))
});
