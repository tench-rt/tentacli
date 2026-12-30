use super::super::decode::handler;

// The aim point uses world pixels. Only a failed placement includes an error
// string.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("slot")?;
    super::types::stack(d)?;
    d.i32("aim_x")?;
    d.i32("aim_y")?;
    if d.flag("failed")? {
        d.string("error")?;
    }
    d.extension(super::super::gnd::map);
    Ok(())
});
