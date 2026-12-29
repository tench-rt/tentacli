use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// In CHalfLifeMultiplay::RestartRound, (0, 228) restores all health
// and (0, 0) resets all FOVs. Count the pair once, at the latter marker.
// For individual players bit 7 selects health, otherwise FOV in degrees.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    value: u8,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.player_id);
    let mut row = serde_json::to_value(&msg)?;
    if id == 0 {
        if msg.value == 0 {
            game.new_round(s);
            row["round_start"] = json!(true);
            row["observed_round"] = json!(game.round);
        } else if msg.value == 228 {
            row["opcode_meaning"] = json!("Reset spectator health for all players");
        }
    } else {
        ensure!(s.player(id), "Invalid HLTV player {id}");
        let stats = game.stats.entry(id).or_default();
        if msg.value & 128 != 0 {
            let hp = i32::from(msg.value & 127);
            row["health"] = json!(hp);
            let dead = hp == 0;
            row["unchanged"] = json!(stats.health == Some(hp) && stats.dead == Some(dead));
            stats.set_dead(s, dead, &mut row);
            stats.health = Some(hp);
            stats.health_sequence = s.sequence;
        } else {
            row["fov"] = json!(msg.value);
            row["unchanged"] = json!(stats.fov == Some(msg.value));
            stats.fov = Some(msg.value);
        }
    }
    Ok(row)
});
