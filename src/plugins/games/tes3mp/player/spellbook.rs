use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Spellbook actions replace (0), add (1) or remove (2) learned spells.
    let action = d.i32("action")?;
    let count = d.count()?;
    let entries = d.array("spellbook", count, |d, _| {
        d.string("id").map(|id| json!({"id": id}))
    })?;
    Ok(json!({"action": action, "count": count, "spellbook": entries}))
});
