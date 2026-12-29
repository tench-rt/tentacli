use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // Actor flags omit the player-only jumping and collision bits.
    Ok(json!({
        "movement_flags": d.u32("movement_flags")?,
        "draw_state": d.u8("draw_state")?,
        "flying": d.flag("flying")?
    }))
}));
