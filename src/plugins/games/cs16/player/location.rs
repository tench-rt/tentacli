use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;

// CBasePlayer::UpdateLocation sends an empty string when the location is cleared.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    location: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.player_id);
    ensure!(s.player(id), "Invalid Location slot");
    game.stats.entry(id).or_default().location = Some(msg.location.string());
    Ok(serde_json::to_value(msg)?)
});
