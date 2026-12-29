use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The base is the low byte of a server netchan sequence. Several packets
// can refer back to the same snapshot if acknowledgements are delayed.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    count: u16,
    from: u8,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    super::types::snapshot(d, s, msg.count, Some(msg.from))
});
