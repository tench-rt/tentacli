use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Global reputation is separate from individual faction reputations.
    Ok(json!({"reputation": d.i32("reputation")?}))
});
