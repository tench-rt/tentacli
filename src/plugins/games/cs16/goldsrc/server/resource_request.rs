use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// HLTV uploads no custom decals. A request from a previous map is stale.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    generation: i32,
    start_index: i32,
}

command_handler!(|d, s| {
    let req = d.read::<Incoming>()?;
    if req.generation == s.generation && req.start_index == 0 {
        s.response
            .commands
            .push(super::super::channel::Command::NoResources);
    }
    Ok(serde_json::to_value(req)?)
});
