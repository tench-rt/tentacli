use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Overrides are pairs of plain RakStrings, one entry per source name.
    let count = d.count()?;
    let overrides = d.array("overrides", count, |d, _| {
        Ok(json!({"from": d.text("from")?, "to": d.text("to")?}))
    })?;
    Ok(json!({"count": count, "overrides": overrides}))
});
