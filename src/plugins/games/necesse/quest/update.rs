use super::super::decode::handler;

// The objective type and count are defined by the previous quest spawn.
handler!(|d| {
    d.i32("quest_uid")?;
    d.blob("update_bytes")?;
    Ok(())
});
