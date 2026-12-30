use super::super::decode::handler;

// Only the listed regions leave the observer's view.
handler!(|d| {
    d.i32("level_hash")?;
    super::types::addresses(d)?;
    Ok(())
});
