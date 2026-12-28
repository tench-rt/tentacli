use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::entity::Reference;
use super::fields::TailText;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ShopProcessor;

impl Processor for ShopProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::SHOP => |p| Open::unpack(p).map(drop),
            Opcode::SHPC => |p| Reference::unpack(p).map(drop),
            Opcode::SHPI => |p| Stock::unpack(p).map(drop),
            Opcode::SHPH => |p| Hostility::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

// SHOP establishes the vendor for subsequent SHPI records. The name
// belongs to this particular shopkeeper, not the shop category.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Open {
    uid: u32,
    shop_type: u8,
    name: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stock {
    item_type: u32,
    status: i8,
    beatitude: i8,
    count: u8,
    appearance: u32,
    // Bits 0..2 are identified, buyback and extra consumable. The high
    // nibble is a trading requirement. Neither coordinate is a world tile.
    shop_flags: u8,
    inventory_x: i8,
    inventory_y: i8,
}

// This is the player's standing with a faction, not a vendor UID.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Hostility {
    wanted_level: u8,
    kills: u16,
    aggressions: u16,
    accessories: u16,
    faction: u32,
}
