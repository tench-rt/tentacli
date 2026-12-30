use super::super::decode::handler;

// The ability index belongs to the individual mob class.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("mob_uid")?;
    d.i16("ability_id")?;
    d.blob("ability_bytes")?;
    Ok(())
});
