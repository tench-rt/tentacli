use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, items, layout};

use super::processors::{Decode, Object};

// Classic clients add one grid index byte per container entry from 6.0.1.7.
const GRID_VERSION: [u8; 4] = [6, 0, 1, 7];

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::WORLD_ITEM_SA => |packet, _| WorldItem::unpack(packet).map(drop),
        Opcode::EQUIP_ITEM => |packet, _| EquipItem::unpack(packet).map(drop),
        Opcode::PROPERTY_LIST_INFO => |packet, _| PropertyListInfo::unpack(packet).map(drop),
        Opcode::REMOVE_OBJECT => |packet, _| Object::unpack(packet).map(drop),
        Opcode::CONTAINER_ITEM => |packet, config| {
            if config.game.version >= GRID_VERSION {
                ContainerUpdate::unpack(packet).map(drop)
            } else {
                LegacyContainerUpdate::unpack(packet).map(drop)
            }
        },
        Opcode::CONTAINER_CONTENTS => |packet, config| {
            if config.game.version >= GRID_VERSION {
                ContainerContents::unpack(packet).map(drop)
            } else {
                LegacyContainerContents::unpack(packet).map(drop)
            }
        },
        Opcode::WORLD_ITEM => |packet, _| protocol::read(packet, |f, _| items::world_item(f)),
        Opcode::OPEN_CONTAINER => open_container,
        Opcode::DROP_FAILED => layout!(serial: u32),
        Opcode::LIFT_REJECT => layout!(reason: u8),
        Opcode::DROP_ACCEPTED => |packet, _| protocol::read(packet, |_, _| Ok(())),
        Opcode::CORPSE_EQUIPMENT => corpse_equipment,
        Opcode::OBJECT_PROPERTIES => {
            |packet, _| protocol::read(packet, |f, _| items::properties(f))
        }
        Opcode::DYE => protocol::inspect,
        _ => return None,
    }))
}

fn open_container(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        layout!(f, serial: u32, gump: u16);
        if f.has("container_type") {
            f.u16("container_type")?;
        }
        Ok(())
    })
}

fn corpse_equipment(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        f.u32("serial")?;
        f.until_zero("equipment", 1, |f| {
            layout!(f, layer: u8, serial: u32);
            Ok(())
        })?;
        Ok(())
    })
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct WorldItem {
    count: u16,
    object_type: u8,
    serial: u32,
    graphic: u16,
    graphic_offset: u8,
    amount: u16,
    amount_copy: u16,
    x: u16,
    y: u16,
    z: i8,
    light: u8,
    hue: u16,
    flags: u8,
    #[br(try)]
    reserved: Option<u16>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct EquipItem {
    serial: u32,
    graphic: u16,
    graphic_offset: i8,
    layer: u8,
    owner: u32,
    hue: u16,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big, import(grid: bool))]
struct ContainerItem {
    serial: u32,
    graphic: u16,
    graphic_offset: i8,
    amount: u16,
    x: u16,
    y: u16,
    #[br(if(grid))]
    grid_index: Option<u8>,
    container: u32,
    hue: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ContainerUpdate {
    #[br(args(true))]
    item: ContainerItem,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyContainerUpdate {
    #[br(args(false))]
    item: ContainerItem,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ContainerContents {
    count: u16,
    #[br(count = count, args { inner: (true,) })]
    items: Vec<ContainerItem>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyContainerContents {
    count: u16,
    #[br(count = count, args { inner: (false,) })]
    items: Vec<ContainerItem>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PropertyListInfo {
    serial: u32,
    hash: u32,
}
