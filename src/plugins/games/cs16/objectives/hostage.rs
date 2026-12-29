use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The radar number is a hostage index independent of the edict table.
// The three signed coordinates use eighths of a map unit.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    initial: u8,
    number: u8,
    origin: [i16; 3],
}

command_handler!(|d, s, game| {
    use crate::plugins::games::cs16::objects::HOSTAGES;
    let msg = d.read::<Incoming>()?;
    let xyz = msg.origin.map(|c| f32::from(c) / 8.0);
    let marker = game.hostages.entry(msg.number).or_default();
    let previous = marker.radar.replace(xyz);
    marker.reported = s.sequence;
    game.match_hostages(s);
    let id = s.id(HOSTAGES + u16::from(msg.number));
    Ok(json!({
        "initial": msg.initial,
        "number": msg.number,
        "origin": msg.origin,
        "position": xyz,
        "object_id": id,
        "kind": "Objective",
        "appeared": previous.is_none(),
        "unchanged": previous == Some(xyz)
    }))
});
