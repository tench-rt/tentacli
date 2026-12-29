use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Movement flags (CreatureStats), then draw state and three independent bits.
    Ok(json!({
        "movement_flags": d.u32("movement_flags")?,
        "draw_state": d.u8("draw_state")?,
        "jumping": d.flag("jumping")?,
        "flying": d.flag("flying")?,
        "no_collision": d.flag("no_collision")?
    }))
});
