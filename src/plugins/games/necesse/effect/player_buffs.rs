use super::super::decode::handler;

// The full list replaces earlier effects for this slot, including any omitted by
// the server.
handler!(|d| {
    d.u8("slot")?;
    d.content("effects", super::types::all)?;
    Ok(())
});
