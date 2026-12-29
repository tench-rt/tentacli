use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Text;

// TypeIO writes a 32-bit UTF-8 byte length here, unlike writeString.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct JsonData {
    // UTF-8 byte count for the following JSON, excluding the length word.
    length: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct ClientMessage {
    // Custom packet type used to look up a text handler on the receiving peer.
    channel: Text,
    // Plugin-defined message. No game-wide schema is implied by the string.
    contents: Text,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct BinaryMessage {
    // Custom binary handler name. TypeIO text has its own presence flag and length.
    channel: Text,
    // Payload bytes after the channel and this short. Their layout belongs to the registered
    // handler.
    length: u16,
}
