use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Server::ParseExec reads a script number only for a class script.
// The observer never executes the script.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    class_script: u8,
    #[br(if(class_script != 0))]
    script_id: Option<u8>,
}

command_handler!(Incoming);
