use super::super::decode::handler;

// The registry ID identifies food consumed by the animal with this UID.
handler!(|d| {
    d.i32("mob_uid")?;
    d.content("food", super::super::inventory::types::stack)?;
    Ok(())
});
