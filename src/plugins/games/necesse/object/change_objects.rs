use super::super::decode::handler;

// Each property is a separate array in ObjectLayerRegistry order.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    let layers = super::super::catalog::OBJECT_LAYER.len();
    d.values("block_ids", layers, |d, k| d.u16(k).map(|_| ()))?;
    d.values("rotations", layers, |d, k| d.u8(k).map(|_| ()))?;
    d.values("player_placed", layers, |d, k| d.flag(k).map(|_| ()))?;
    Ok(())
});
