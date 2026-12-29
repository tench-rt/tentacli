use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// BombDrop uses three WRITE_COORD values (1/8 map unit) followed by
// BOMB_FLAG_DROPPED (0) or BOMB_FLAG_PLANTED (1). The flag does not
// identify a carrier. The server may mask the exact position with zeros.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    origin: [i16; 3],
    planted: u8,
}

command_handler!(|d, s, game| {
    use crate::plugins::games::cs16::objects::BOMB;
    let msg = d.read::<Incoming>()?;
    let xyz = msg.origin.map(|c| f32::from(c) / 8.0);
    let status = if msg.planted == 1 {
        "planted"
    } else {
        "dropped"
    };
    let position = (msg.origin != [0; 3]).then_some(xyz);
    let changed = game
        .bomb
        .as_ref()
        .is_none_or(|b| b.status != status || b.position != position);
    game.bomb_status(status, None, position);
    Ok(json!({
        "origin": msg.origin,
        "planted": msg.planted,
        "object_id": s.id(BOMB),
        "kind": "Objective",
        "position": position,
        "bomb_event": status,
        "unchanged": !changed
    }))
});
