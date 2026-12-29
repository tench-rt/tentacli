use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Outstanding crime bounty in gold.
    Ok(json!({"bounty": d.i32("bounty")?}))
});
