use super::super::decode::handler;

// The status line is colored using the packed Java Color RGB value.
handler!(|d| {
    d.content("message", super::types::message)?;
    d.u32("color")?;
    d.f32("seconds")?;
    Ok(())
});
