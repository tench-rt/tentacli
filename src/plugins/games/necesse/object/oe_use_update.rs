use super::super::decode::handler;

// The UID identifies an individual user. The count aggregates all users of the
// object.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.i32("mob_uid")?;
    d.flag("using")?;
    d.u16("users")?;
    Ok(())
});
