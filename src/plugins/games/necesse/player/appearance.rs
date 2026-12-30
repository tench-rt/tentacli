use super::super::decode::handler;

// A full appearance can supply a name after movement has already identified this slot.
handler!(|d| {
    d.u8("slot")?;
    d.i32("character_id")?;
    d.group("look", super::types::look)?;
    d.string("name")?;
    Ok(())
});
