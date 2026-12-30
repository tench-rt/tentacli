use super::super::{catalog, decode::Decoder, gnd, inventory};
use anyhow::Result;

pub(super) fn damage_type(d: &mut Decoder<'_>) -> Result<()> {
    let kind = d.u8("damage_type_id")?;
    if let Some(name) = catalog::DAMAGE_TYPE.get(kind as usize) {
        d.set("damage_type", *name);
    }
    Ok(())
}

// GameDamage describes an attack before mitigation. Both multipliers
// default to 1.0 and are omitted in the common case.
pub(in super::super) fn damage(d: &mut Decoder<'_>) -> Result<()> {
    damage_type(d)?;
    d.f32("damage")?;
    d.f32("armor_penetration")?;
    d.f32("base_crit_chance")?;
    if d.flag("scales_player_damage")? {
        d.f32("player_multiplier")?;
    }
    if d.flag("scales_final_damage")? {
        d.f32("final_multiplier")?;
    }
    Ok(())
}

pub(super) fn aim(d: &mut Decoder<'_>) -> Result<()> {
    d.u8("slot")?;
    d.f32("x")?;
    d.f32("y")?;
    d.i32("aim_x")?;
    d.i32("aim_y")?;
    Ok(())
}

pub(super) fn weapon(d: &mut Decoder<'_>) -> Result<()> {
    d.u16("seed")?;
    d.content("weapon", inventory::types::stack)
}

pub(super) fn attack(d: &mut Decoder<'_>) -> Result<()> {
    aim(d)?;
    d.i16("animation")?;
    weapon(d)?;
    d.extension(|d| {
        gnd::map(d)?;
        d.flag("force_position")?;
        Ok(())
    });
    Ok(())
}
