use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The killer is either a player GUID or a cell reference and a known name.
    Ok(json!({
        "death_state": d.u8("death_state")?,
        "killer": d.target("killer")?
    }))
});
