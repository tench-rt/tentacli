use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// Player zero denotes a server message. The template can be followed by player and chat text parameters.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    text: Text,
}

command_handler!(|d, _s| {
    let mut row = d.value::<Incoming>()?;
    let mut params = Vec::new();
    while d.remaining() > 0 {
        params.push(d.string(&format!("arguments/{}", params.len()))?);
    }
    row["arguments"] = json!(params);
    Ok(row)
});
