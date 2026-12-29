use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // 0 regular resurrection, 1 Imperial shrine, 2 Tribunal temple.
    Ok(json!({"destination": d.u32("destination")?}))
});
