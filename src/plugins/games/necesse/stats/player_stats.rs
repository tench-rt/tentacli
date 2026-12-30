use super::super::decode::handler;

// The character's story and the force-update bit share the flag cursor of the counters.
handler!(|d| {
    super::types::full(d)?;
    d.group("story", |d| super::super::quest::types::story(d, false))?;
    d.flag("force_update")?;
    Ok(())
});
