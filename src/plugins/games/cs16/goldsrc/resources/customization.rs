use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Custom sprays include a 16-byte digest when RES_CUSTOM (bit 2) is set.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    slot: u8,
    resource_type: u8,
    name: Text,
    index: u16,
    size: u32,
    flags: u8,
    #[br(if(flags & 4 != 0))]
    digest: Option<[u8; 16]>,
}

command_handler!(Incoming);
