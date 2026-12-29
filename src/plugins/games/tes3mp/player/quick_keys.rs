use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // UNASSIGNED (3) clears a hotkey without transmitting an item ID.
    let count = d.count()?;
    let keys = d.array("keys", count, |d, _| {
        let mut key = json!({"key_type": d.i32("key_type")?, "slot": d.u16("slot")?});
        if key["key_type"] != 3 {
            key["item"] = d.text("item")?.into();
        }
        Ok(key)
    })?;
    Ok(json!({"count": count, "keys": keys}))
});
