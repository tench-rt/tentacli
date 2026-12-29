use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CHalfLifeMultiplay::Broadcast sends a zero source and a %!MRAD_
// sentence. Player radio uses its one-based slot. Normal pitch is 100.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    sentence: Text,
    pitch: u16,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    let token = msg.sentence.string();
    if let Some(phrase) = super::types::radio_phrase(&token) {
        row["radio"] = phrase.into();
    } else if msg.player_id == 0 {
        super::types::announcement(s, game, &mut row, token.trim());
    }
    Ok(row)
});
