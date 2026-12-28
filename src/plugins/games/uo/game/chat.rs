use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::fields::{FixedString, UnicodeString};
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, layout, messages};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::ASCII_MESSAGE => |packet, _| AsciiMessage::unpack(packet).map(drop),
        Opcode::UNICODE_MESSAGE => |packet, _| UnicodeMessage::unpack(packet).map(drop),
        Opcode::LOCALIZED_MESSAGE => |packet, _| LocalizedMessage::unpack(packet).map(drop),
        Opcode::ASCII_SPEECH => layout!(action: u8, data: tail),
        Opcode::CHAT_MESSAGE => |packet, _| protocol::read(packet, |f, _| messages::chat(f)),
        Opcode::LOCALIZED_AFFIX => |packet, _| protocol::read(packet, |f, _| messages::affix(f)),
        Opcode::ASCII_PROMPT | Opcode::UNICODE_PROMPT | Opcode::CHANGE_SPEECH_COLORS => {
            protocol::inspect
        }
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct AsciiMessage {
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
struct UnicodeMessage {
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
struct LocalizedMessage {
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
