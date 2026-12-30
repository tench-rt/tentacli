use super::super::decode::handler;

// Map markers use tile coordinates rather than actor pixel positions.
handler!(|d| {
    d.u16("icon_id")?;
    d.group("name", super::super::social::types::message)?;
    d.group("level", super::super::level::types::identifier)?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    Ok(())
});
