use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// EndRoundMessage sends localization keys, not localized win text.
// TextMsg starts with a HUD destination (1 console notifications, 2
// console, 3 chat, 4 center, 5 radio) followed by a token and optional arguments.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    destination: u8,
    token: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    let mut args = Vec::new();
    while d.remaining() > 0 {
        args.push(d.string(&format!("arguments/{}", args.len()))?);
    }
    row["arguments"] = json!(args);
    let token = msg.token.string();
    if msg.destination == 4
        && let Some(reason) = crate::plugins::games::cs16::teams::Join::restriction(token.trim())
    {
        row["team_restriction"] = json!(reason);
        game.joining.reject(reason, &mut s.response);
        return Ok(row);
    }
    if !super::types::radio_text(s, &mut row, token.trim(), &args) {
        if let Some(phrase) = super::types::radio_phrase(&token) {
            row["radio"] = json!(phrase);
        } else {
            super::types::announcement(s, game, &mut row, token.trim());
        }
    }
    Ok(row)
});
