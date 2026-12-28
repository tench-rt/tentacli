use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ChestProcessor;

impl Processor for ChestProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::CHST => |p| Open::unpack(p).map(drop),
            Opcode::CITM => |p| Contents::unpack(p).map(drop),
            Opcode::CCLS => |p| Close::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::LOOT => |p| Loot::unpack(p).map(drop),
            Opcode::RCIT => |p| Remove::unpack(p).map(drop),
            Opcode::CCLS => |p| ClientClose::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Open {
    uid: u32,
    chest_type_flag: u8,
}

// The host's CITM ends with stack and grid placement. Client RCIT starts
// with a slot, shifting the item fields despite the equal packet lengths.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Contents {
    item_type: u32,
    status: u32,
    beatitude: i32,
    count: u32,
    appearance: u32,
    identified: u8,
    new_stack: u8,
    x: u8,
    y: u8,
}

// The server's CCLS has no body. A client closing a chest sends its slot.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Close {}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Loot {
    appearance: u32,
    player: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Remove {
    player: u8,
    item_type: u32,
    status: u32,
    beatitude: i32,
    count: u32,
    appearance: u32,
    identified: u8,
    // net.cpp reads the void chest flag at byte 27 and skips byte 26.
    reserved: u8,
    void_chest: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ClientClose {
    player: u8,
}
