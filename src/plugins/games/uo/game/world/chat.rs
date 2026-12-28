use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::fields::{FixedString, UnicodeString};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct AsciiMessage {
    serial: u32,
    graphic: u16,
    message_type: u8,
    hue: u16,
    font: u16,
    name: FixedString<30>,
    text: NullTerminated<String>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct UnicodeMessage {
    serial: u32,
    graphic: u16,
    message_type: u8,
    hue: u16,
    font: u16,
    language: FixedString<4>,
    name: FixedString<30>,
    text: UnicodeString,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LocalizedMessage {
    serial: u32,
    graphic: u16,
    message_type: u8,
    hue: u16,
    font: u16,
    localized_text_id: u32,
    name: FixedString<30>,
    #[br(little)]
    arguments: UnicodeString,
}
