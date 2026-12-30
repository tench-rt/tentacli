use super::super::decode::handler;

// A mob update addresses a single slot directly. Empty stacks clear the slot.
handler!(|d| {
    d.i32("mob_uid")?;
    d.u16("inventory_slot")?;
    d.content("stack", super::types::stack)?;
    Ok(())
});
