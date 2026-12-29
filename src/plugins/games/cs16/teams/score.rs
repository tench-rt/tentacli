use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// CHalfLifeMultiplay::UpdateTeamScores sends one team name and its total round wins.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    team: Text,
    wins: i16,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let team = msg.team.string();
    let mut row = serde_json::to_value(&msg)?;
    if let Some(key) = crate::plugins::games::cs16::objects::team_key(&team) {
        row["object_id"] = json!(s.id(key));
        row["kind"] = json!("Team");
        let previous = game.scores.insert(team, (msg.wins, s.sequence));
        row["unchanged"] = json!(previous.is_some_and(|(score, _)| score == msg.wins));
    }
    Ok(row)
});
