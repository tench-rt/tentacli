use super::super::decode::handler;

// This replaces all character partitions, including equipment sets and shared
// storage.
handler!(|d| {
    d.u8("slot")?;
    d.content("inventory", super::types::player)?;
    Ok(())
});
