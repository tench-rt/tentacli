use super::super::decode::handler;

// A checksum of the region set loaded by the receiver, not an actual region update.
handler!(|d| {
    d.group("level", super::super::level::types::identifier)?;
    d.i32("regions_hash")?;
    Ok(())
});
