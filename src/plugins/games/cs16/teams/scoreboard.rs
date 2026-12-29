use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// ScoreInfo in player.cpp uses signed shorts. Frags can be negative.
// The legacy class field is zero in standard CS. Team 1 is T, 2 CT and 3 spectator.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    frags: i16,
    deaths: i16,
    class: i16,
    team_index: i16,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let slot = u16::from(msg.player_id);
    ensure!(s.player(slot), "Invalid ScoreInfo slot {slot}");
    let stats = game.stats.entry(slot).or_default();
    let mut row = serde_json::to_value(&msg)?;
    let team = crate::plugins::games::cs16::objects::team_name(msg.team_index);
    row["unchanged"] = json!(
        stats.frags == Some(msg.frags)
            && stats.deaths == Some(msg.deaths)
            && stats.team.as_deref() == team
    );
    stats.frags = Some(msg.frags);
    stats.score_sequence = s.sequence;
    stats.deaths = Some(msg.deaths);
    stats.set_team(s, team.map(str::to_owned), &mut row);
    if let Some(team) = team {
        row["team"] = json!(team);
    }
    Ok(row)
});
