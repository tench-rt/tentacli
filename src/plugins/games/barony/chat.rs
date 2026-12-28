use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::TailText;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::BUBL => |p| Dialogue::unpack(p).map(drop),
            Opcode::CALL => |p| {
                if p.content.body.len() == 14 {
                    TileCallout::unpack(p).map(drop)
                } else {
                    Callout::unpack(p).map(drop)
                }
            },
            Opcode::CMSG => |p| LobbyMessage::unpack(p).map(drop),
            Opcode::MSGS => |p| GameMessage::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::MSGS => |p| ClientMessage::unpack(p).map(drop),
            Opcode::CMSG => |p| LobbyMessage::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LobbyMessage {
    color: u32,
    message: TailText,
}

// net.cpp adds the message-type mask to host messages. The client sends
// its slot and color before the text.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GameMessage {
    color: u32,
    message_type: u32,
    message: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ClientMessage {
    player: u8,
    color: u32,
    // At least one character and its NUL terminator.
    #[br(assert(message.len() >= 2))]
    message: TailText,
}

// The dialogue type belongs to WorldTooltipDialogue, not a monster type.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Dialogue {
    uid: u32,
    dialogue_type: u8,
    message: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Callout {
    player: u8,
    uid: u32,
    command: u8,
    help_flags: u32,
}

// A zero UID in the longer form selects the center of the given tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TileCallout {
    player: u8,
    uid: u32,
    command: u8,
    help_flags: u32,
    tile_x: u16,
    tile_y: u16,
}
