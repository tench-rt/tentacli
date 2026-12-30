use super::super::decode::handler;

// Direct updates snap to the position. The teleport counter rejects old movement after a warp.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("slot")?;
    d.flag("spawned")?;
    d.flag("direct")?;
    d.i8("teleport_sequence")?;
    d.record::<super::super::mob::types::Position>("position")?;
    super::types::motion(d)?;
    Ok(())
});
