use super::super::decode::handler;

// The seed follows an inline, variable-length map of firework parameters.
handler!(|d| {
    d.i32("level_hash")?;
    d.f32("x")?;
    d.f32("y")?;
    d.i32("height")?;
    d.f32("size")?;
    d.extension(|d| {
        super::super::gnd::map(d)?;
        d.i32("seed")?;
        Ok(())
    });
    Ok(())
});
