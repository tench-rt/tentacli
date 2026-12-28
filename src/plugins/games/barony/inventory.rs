use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::entity::Reference;
use super::fields::Fixed;
use super::fields::HexTail;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::BREK | Opcode::BELI => |p| Reference::unpack(p).map(drop),
            Opcode::ATTI => |p| Attracted::unpack(p).map(drop),
            Opcode::GHOI => |p| Pushed::unpack(p).map(drop),
            Opcode::ITEM | Opcode::ITEQ => |p| Receive::unpack(p).map(drop),
            Opcode::ITMU => |p| GroundItem::unpack(p).map(drop),
            Opcode::ARMR => |p| Armor::unpack(p).map(drop),
            Opcode::GOLD => |p| Gold::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::USEI | Opcode::DROP | Opcode::EQUI | Opcode::EQUS => {
                |p| ItemRequest::unpack(p).map(drop)
            }
            Opcode::ITMU => |p| Details::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Receive {
    item_type: u32,
    status: u32,
    beatitude: i32,
    count: u32,
    appearance: u32,
    owner_uid: u32,
    identified: u8,
}

// The host packs ITMU's item attributes into two big-endian words. The
// blessing is a signed byte here and a signed 32-bit value in ITEM.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GroundItem {
    uid: u32,
    item_type: u16,
    identified: u16,
    status: u8,
    beatitude: i8,
    count: u8,
    appearance: u8,
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Armor {
    equipment_slot: u8,
    status: u8,
    // Only the extended ARMR form identifies the affected item.
    #[br(try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    item_type: Option<u16>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Gold {
    gold: u32,
}

// Inventory requests are decoded from recordings only. No gameplay type
// in this module implements BinWrite.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ItemRequest {
    item_type: u32,
    status: u32,
    beatitude: i32,
    count: u32,
    appearance: u32,
    identified: u8,
    player: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Details {
    player: u8,
    uid: u32,
}

// Ghost pushes and attraction update items in 1/32 world units. Only
// attraction carries a second UID, the entity the item follows.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Pushed {
    uid: u32,
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    z: Fixed<i16, 32>,
    vel_x: Fixed<i16, 32>,
    vel_y: Fixed<i16, 32>,
    vel_z: Fixed<i16, 32>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Attracted {
    uid: u32,
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    z: Fixed<i16, 32>,
    vel_x: Fixed<i16, 32>,
    vel_y: Fixed<i16, 32>,
    vel_z: Fixed<i16, 32>,
    follow_uid: u32,
}
