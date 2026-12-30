use super::super::decode::handler;

// Character downloads are save data, never submitted by the observer.
handler!(|d| {
    d.i32("character_id")?;
    d.opaque("character_bytes", d.left())?;
    Ok(())
});
