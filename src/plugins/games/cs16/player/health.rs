use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// ReGameDLL's spectator scoreboard uses -1 for hidden health. Zero is
// an observed death, so do not conflate the two values.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    health: i32,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.player_id);
    ensure!(s.player(id), "Invalid HealthInfo slot");
    let stats = game.stats.entry(id).or_default();
    let value = (msg.health >= 0).then_some(msg.health);
    let mut row = serde_json::to_value(&msg)?;
    row["unchanged"] = json!(stats.health == value);
    if value.is_some() {
        stats.health = value;
        stats.health_sequence = s.sequence;
    }
    row["hidden"] = json!(value.is_none());
    Ok(row)
});
