use super::super::decode::handler;

// Only the local slot changing level resets the observer window.
handler!(|d| {
    d.u8("slot")?;
    d.group("level", super::super::level::types::identifier)?;
    d.flag("mount_follows")?;
    Ok(())
});
