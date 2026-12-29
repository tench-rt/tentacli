use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Powers have an in-game start day and double-precision hour.
    let count = d.count()?;
    let powers = d.array("powers", count, |d, _| {
        Ok(json!({
            "id": d.string("id")?,
            "day": d.i32("day")?,
            "hour": d.double("hour")?
        }))
    })?;
    Ok(json!({"count": count, "powers": powers}))
});
