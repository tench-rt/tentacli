use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Level progress counts major/minor skill increases towards the next level.
    Ok(json!({"level": d.i32("level")?, "progress": d.i32("progress")?}))
});
