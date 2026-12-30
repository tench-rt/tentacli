use super::super::decode::Decoder;
use anyhow::Result;

pub(super) fn target(d: &mut Decoder<'_>) -> Result<()> {
    if d.u8("target_type")? != 0 {
        d.u8("target_slot")?;
    }
    Ok(())
}

// Drops from a dead player may be restored to the original inventory slot.
pub(super) fn death(d: &mut Decoder<'_>) -> Result<()> {
    if d.flag("death_drop")? {
        d.private_id("owner_redacted")?;
        d.u16("inventory_id")?;
        d.u16("inventory_slot")?;
        d.flag("death_locked")?;
    }
    Ok(())
}
