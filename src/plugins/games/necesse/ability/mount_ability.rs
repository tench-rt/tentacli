use super::super::decode::handler;

// The slot identifies the rider. The mount UID selects the ability implementation.
handler!(|d| {
    d.u8("slot")?;
    d.i32("mount_uid")?;
    d.blob("ability_bytes")?;
    Ok(())
});
