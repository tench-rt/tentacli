use super::super::decode::handler;

// The server lists the regions it currently streams to this slot.
handler!(|d| {
    d.i32("level_hash")?;
    super::types::addresses(d)?;
    Ok(())
});
