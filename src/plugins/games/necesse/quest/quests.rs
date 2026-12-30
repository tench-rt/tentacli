use super::super::decode::handler;

// Quests is a sequence of typed spawns interleaved with tracking flags.
handler!(|d| {
    let mut index = 0;
    while d.left() != 0 {
        d.group(&format!("quest_{index}"), |d| {
            let id = d.u16("quest_id")?;
            super::types::spawn(d, id)?;
            d.flag("tracked")?;
            Ok(())
        })?;
        index += 1;
    }
    Ok(())
});
