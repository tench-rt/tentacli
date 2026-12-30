use super::super::decode::handler;

// The extra mob UID identifies the target of the item interaction.
handler!(|d| {
    super::types::aim(d)?;
    d.i32("mob_uid")?;
    super::types::weapon(d)?;
    d.extension(super::super::gnd::map);
    Ok(())
});
