use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // Unlike player death, actor death carries the victim's base record ID
    // and a separate flag for skipping its death animation.
    Ok(json!({
        "ref_id": d.text("ref_id")?,
        "death_state": d.u8("death_state")?,
        "instant": d.flag("instant")?,
        "killer": d.target("killer")?
    }))
}));
