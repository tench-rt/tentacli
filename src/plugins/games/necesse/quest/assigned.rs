use super::super::decode::handler;

// The registry type selects how to locate the quest UID and objective counters.
handler!(|d| {
    let id = d.u16("quest_id")?;
    d.flag("new")?;
    super::types::spawn(d, id)?;
    Ok(())
});
