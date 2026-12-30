use super::super::decode::handler;

// Player respawn position in world pixels. The observer never requests respawn.
handler!(|d| {
    d.u8("slot")?;
    d.group("level", super::super::level::types::identifier)?;
    d.i32("x")?;
    d.i32("y")?;
    Ok(())
});
