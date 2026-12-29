use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The engine sends "reconnect" on a level change. Restart sign-on on
// this channel only. Never run arbitrary console commands or redirects.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    text: Text,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    let text = msg.text.string();
    if text.trim().eq_ignore_ascii_case("reconnect") {
        s.reset();
        s.response.reconnect = true;
        s.response.send("new");
    } else if text.trim().eq_ignore_ascii_case("retry") {
        s.response.disconnect = Some(2);
    }
    Ok(json!({"text":text}))
});
