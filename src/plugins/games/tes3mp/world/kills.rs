use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Counts refer to base records. Multiple instances share the total.
    let count = d.count()?;
    let kills = d.array("kills", count, |d, _| {
        Ok(json!({"ref_id": d.string("ref_id")?, "number": d.i32("number")?}))
    })?;
    Ok(json!({"count": count, "kills": kills}))
});
