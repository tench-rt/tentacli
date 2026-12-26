use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct WorldItem {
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
pub(super) struct EquipItem {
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
pub(super) struct ContainerUpdate {
    #[br(args(true))]
    item: ContainerItem,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LegacyContainerUpdate {
    #[br(args(false))]
    item: ContainerItem,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct ContainerContents {
    count: u16,
    #[br(count = count, args { inner: (true,) })]
    items: Vec<ContainerItem>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LegacyContainerContents {
    count: u16,
    #[br(count = count, args { inner: (false,) })]
    items: Vec<ContainerItem>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct PropertyListInfo {
    serial: u32,
    hash: u32,
}
