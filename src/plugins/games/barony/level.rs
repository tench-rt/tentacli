use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::TailText;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct LevelProcessor;

impl Processor for LevelProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::LVLC | Opcode::LVLR => |p| Change::unpack(p).map(drop),
            Opcode::WALC | Opcode::WALD | Opcode::WACD => |p| Wall::unpack(p).map(drop),
            Opcode::MAPT => |p| Tile::unpack(p).map(drop),
            Opcode::PMAP => |p| Ping::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::PMAP => |p| Ping::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

// LVLC also serves as a periodic check. Branch, seed and UID baseline
// distinguish maps with the same displayed level number.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Change {
    secret_level: u8,
    map_seed: u32,
    last_entity_uid: u32,
    level: u8,
    custom_map: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Tile {
    tile_x: u16,
    tile_y: u16,
    flags_set: u32,
    flags_removed: u32,
    layer: u8,
}

// PMAP addresses minimap tiles with one byte per axis.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ping {
    player: u8,
    tile_x: u8,
    tile_y: u8,
    ping_type: u8,
    radius: u8,
}

// These three messages address the obstacle layer in tiles, not world units.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Wall {
    tile_x: u16,
    tile_y: u16,
}
