use super::super::decode::handler;

// Only a full refresh sends the cap. Current resilience can have a fractional
// part.
handler!(|d| {
    d.i32("mob_uid")?;
    if d.flag("full")? {
        d.i32("max_resilience")?;
    }
    super::types::resilience(d)?;
    Ok(())
});
