use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// Classic clients add one grid index byte per container entry from 6.0.1.7.
pub(super) const GRID_VERSION: [u8; 4] = [6, 0, 1, 7];

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big, import(grid: bool))]
pub(super) struct ContainerItem {
    // Serial of this item instance. Other items can share its art ID.
    serial: u32,
    // Base art ID for the inventory icon.
    graphic: u16,
    // Signed adjustment to the base graphic. It does not change the item serial.
    graphic_offset: i8,
    // Quantity in this stack. The container packet count measures records instead.
    amount: u16,
    // Pixel offsets within the container window, independent of world coordinates.
    x: u16,
    y: u16,
    // Enhanced Client slot within the container. ServUO uses 0xFF for an unassigned slot.
    #[br(if(grid))]
    grid_index: Option<u8>,
    // Parent container serial. Every entry carries it, even inside a counted batch.
    container: u32,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
}
