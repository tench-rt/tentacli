use super::super::decode::handler;
use super::super::decode::{Decoder, Position};
use super::types::{Layout, batch};
use serde_json::json;

// Only temporary summons have an effect, spell, duration and master.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["position"] = json!(d.record::<Position, 24>("position", false)?);
    item["summon"] = d.flag("summon")?.into();
    if item["summon"] == true {
        item["effect_id"] = d.i32("effect_id")?.into();
        item["spell"] = d.string("spell")?.into();
        item["duration"] = d.float("duration")?.into();
        item["master"] = d.field("master", Decoder::subject)?;
    }
    Ok(item)
}));
