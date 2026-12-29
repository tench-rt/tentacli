use crate::plugins::games::mindustry::world::Terrain;

// Blocks.load in v160.9. Payload.write supplies the block ID, not its size.
// These are the multi-tile types supported by the building payload reader.
pub fn size(name: &str) -> i32 {
    match name {
        "copper-wall-large"
        | "titanium-wall-large"
        | "thorium-wall-large"
        | "distributor"
        | "rotary-pump"
        | "liquid-container"
        | "reinforced-pump"
        | "reinforced-liquid-container"
        | "power-node-large"
        | "mechanical-drill"
        | "pneumatic-drill"
        | "container"
        | "reinforced-container" => 2,
        "impulse-pump"
        | "liquid-tank"
        | "reinforced-liquid-tank"
        | "battery-large"
        | "laser-drill"
        | "core-shard"
        | "vault"
        | "reinforced-vault"
        | "ground-factory"
        | "air-factory"
        | "naval-factory"
        | "additive-reconstructor" => 3,
        "blast-drill" | "core-foundation" | "core-bastion" => 4,
        "core-nucleus" | "core-citadel" | "multiplicative-reconstructor" => 5,
        "core-acropolis" => 6,
        "exponential-reconstructor" => 7,
        "tetrative-reconstructor" => 9,
        _ => 1,
    }
}

// Block.offset is half a tile on even-sized blocks. World.toTile rounds
// toward positive infinity at a tie, including at the negative map edge.
fn coordinate(value: f32, size: i32) -> Option<i32> {
    let offset = if size % 2 == 0 { 4.0 } else { 0.0 };
    let cell = ((value - offset) / 8.0 + 0.5).floor();
    (0.0..=u16::MAX as f32)
        .contains(&cell)
        .then_some(cell as i32)
}

pub fn cells(terrain: &Terrain, center: u32, size: i32) -> impl Iterator<Item = u32> + use<> {
    // Tile.setBlock uses the lower central tile when the side length is even.
    let x = (center >> 16) as i32 - (size - 1) / 2;
    let y = (center & 0xffff) as i32 - (size - 1) / 2;
    terrain.positions(x, y, x + size - 1, y + size - 1)
}

pub(super) fn vacant(terrain: &Terrain, name: &str, x: f32, y: f32) -> Option<u32> {
    let size = size(name);
    let center = (coordinate(x, size)? as u32) << 16 | coordinate(y, size)? as u32;
    // PayloadComp.tryDropPayload checks acceptors first. Never overwrite an
    // occupied footprint or infer placement from a clipped map rectangle.
    let mut count = 0;
    for tile in cells(terrain, center, size) {
        if terrain.block(tile) != Some(0) {
            return None;
        }
        count += 1;
    }
    (count == size * size).then_some(center)
}
