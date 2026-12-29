use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The header GUID names the authority. This message has no actor count.
    Ok(json!({"cell": d.cell("cell")?}))
});
