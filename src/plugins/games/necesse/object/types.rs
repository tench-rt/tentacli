use super::super::decode::Decoder;
use anyhow::Result;

pub(super) fn damage(d: &mut Decoder<'_>) -> Result<()> {
    d.i32("total_damage")?;
    d.i32("added_damage")?;
    d.flag("destroyed")?;
    d.flag("extended_recovery")?;
    d.flag("show_effect")?;
    d.i32("mouse_x")?;
    d.i32("mouse_y")?;
    Ok(())
}
