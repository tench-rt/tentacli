use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Scale is a multiplier. The creature form is a record ID, not a network ID.
    Ok(json!({
        "scale": d.float("scale")?,
        "werewolf": d.flag("werewolf")?,
        "display_name": d.flag("display_name")?,
        "creature": d.string("creature")?
    }))
});
