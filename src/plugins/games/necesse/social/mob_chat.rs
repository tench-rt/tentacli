use super::super::decode::handler;

// The emitter is a mob instance. The last bit selects a floating label.
handler!(|d| {
    d.i32("mob_uid")?;
    d.content("message", super::types::message)?;
    d.flag("floating")?;
    Ok(())
});
