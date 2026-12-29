use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Only complete quest entries (0) include an actor and an optional
    // calendar date. A quest index update (1) ends after the index.
    let count = d.count()?;
    let entries = d.array("entries", count, |d, _| {
        let mut entry = json!({
            "entry_type": d.i32("entry_type")?,
            "quest": d.string("quest")?,
            "index": d.i32("index")?
        });
        if entry["entry_type"] == 0 {
            entry["actor"] = d.string("actor")?.into();
            entry["timestamp"] = d.flag("timestamp")?.into();
            if entry["timestamp"] == true {
                entry["days_passed"] = d.i32("days_passed")?.into();
                entry["month"] = d.i32("month")?.into();
                entry["day"] = d.i32("day")?.into();
            }
        }
        Ok(entry)
    })?;
    Ok(json!({"count": count, "entries": entries}))
});
