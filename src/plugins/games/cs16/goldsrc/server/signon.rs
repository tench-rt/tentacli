use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// SV_Spawn_f ends sign-on with stage 1. Both players and proxies must
// request entity delivery before choosing their role in the game DLL.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    stage: u8,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    if msg.stage == 1 {
        s.response.send("sendents");
        s.response.ready = true;
    }
    Ok(serde_json::to_value(msg)?)
});
