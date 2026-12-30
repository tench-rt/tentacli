use super::super::decode::handler;

// The range uses pixels. The following target format is chosen by the projectile
// class.
handler!(|d| {
    d.i32("projectile_uid")?;
    super::types::position(d)?;
    d.i32("range")?;
    d.blob("target_bytes")?;
    Ok(())
});
