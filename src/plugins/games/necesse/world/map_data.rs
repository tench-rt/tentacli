use super::super::decode::handler;

// The map is a player discovery overlay, separate from collision and terrain data.
handler!(|d| {
    d.u16("source_slot")?;
    d.blob("map_bytes")?;
    Ok(())
});
