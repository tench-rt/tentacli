use super::super::decode::handler;

// This is a display hint. The world entity can remain after a partial pickup.
handler!(|d| {
    d.registry("item", super::super::catalog::ITEM)?;
    d.i32("amount")?;
    d.flag("play_sound")?;
    Ok(())
});
