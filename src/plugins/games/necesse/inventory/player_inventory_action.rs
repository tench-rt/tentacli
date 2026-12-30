use super::super::decode::handler;

// The selected hotbar slot and both visibility flags travel together with no stack
// data.
handler!(|d| {
    d.u8("slot")?;
    d.u8("selected_slot")?;
    d.flag("inventory_open")?;
    d.flag("creative_menu")?;
    Ok(())
});
