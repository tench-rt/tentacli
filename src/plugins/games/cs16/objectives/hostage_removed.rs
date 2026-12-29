use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// HostageK removes this numbered radar marker. The reason is not encoded.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    number: u8,
}

command_handler!(|d, s, game| {
    use crate::plugins::games::cs16::objects::HOSTAGES;
    let msg = d.read::<Incoming>()?;
    let key = HOSTAGES + u16::from(msg.number);
    let id = s.id(key);
    if game.hostages.remove(&msg.number).is_some() {
        s.retire(key);
    }
    Ok(json!({"number":msg.number,"object_id":id,"kind":"Objective"}))
});
