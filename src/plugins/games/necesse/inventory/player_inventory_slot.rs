use super::super::decode::handler;

// The first slot identifies the player. The last index selects a stack in one
// partition.
handler!(|d| {
    d.u8("slot")?;
    d.u16("inventory_id")?;
    d.u16("inventory_slot")?;
    d.content("stack", super::types::stack)?;
    Ok(())
});
