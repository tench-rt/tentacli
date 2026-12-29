use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The player byte is the one-based edict number. UNASSIGNED clears membership.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    team: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let team = msg.team.string();
    let slot = u16::from(msg.player_id);
    ensure!(s.player(slot), "Invalid TeamInfo slot {slot}");
    let stats = game.stats.entry(slot).or_default();
    let mut row = serde_json::to_value(&msg)?;
    let next = (team != "UNASSIGNED" && !team.is_empty()).then(|| team.clone());
    row["unchanged"] = json!(stats.team == next);
    stats.set_team(s, next, &mut row);
    Ok(row)
});
