use super::super::decode::handler;

// An unsigned gate ID of 65535 clears the gate and omits the nested state.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    let gate = d.registry("gate", super::super::catalog::LOGIC_GATE)?;
    if gate != u16::MAX {
        d.content("state", |d| super::super::level::types::gate(d, gate))?;
    }
    Ok(())
});
