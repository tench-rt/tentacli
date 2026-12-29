use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The radar carries WRITE_COORD positions in signed eighths of a map unit.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    origin: [i16; 3],
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.player_id);
    ensure!(s.player(id), "Invalid Radar slot");
    let xyz = msg.origin.map(|c| f32::from(c) / 8.0);
    game.stats.entry(id).or_default().radar = Some(xyz);
    let mut row = serde_json::to_value(msg)?;
    row["position"] = json!(xyz);
    Ok(row)
});
