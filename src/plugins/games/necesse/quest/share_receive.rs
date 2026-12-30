use super::super::decode::handler;

// The first slot identifies the player offering the quest. Titles may be
// localization keys.
handler!(|d| {
    d.u8("slot")?;
    d.i32("quest_uid")?;
    d.content("title", super::super::social::types::message)?;
    Ok(())
});
