use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The player with the header GUID controls weather in this region.
    Ok(json!({"region": d.string("region")?}))
});
