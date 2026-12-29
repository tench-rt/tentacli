//! Shared parts of PacketPlayer* and PacketActor* in TES3MP 0.8.1.
//! Only decode actions reported by the server.

use super::decode::{Decoder, Position};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

fn projectile(d: &mut Decoder<'_>) -> Result<Value> {
    // ProjectileOrigin writes XYZ and then the quaternion component by
    // component, unlike an ESM::Position packed as a single C++ record.
    d.field("projectile", |d| {
        Ok(json!({
            "origin": d.array("origin", 3, |d,_|d.float_component())?,
            "orientation": d.array("orientation", 4, |d,_|d.float_component())?
        }))
    })
}

pub(super) fn attack(d: &mut Decoder<'_>) -> Result<Value> {
    let target = d.field("target", Decoder::subject)?;
    let kind = d.u8("attack_type")?;
    let mut value = json!({
        "target": target,
        "attack_type": kind,
        "pressed": d.flag("pressed")?,
        "success": d.flag("success")?,
        "hit": d.flag("hit")?
    });
    match kind {
        0 => value["animation"] = d.string("animation")?.into(),
        1 => {
            value["strength"] = d.float("strength")?.into();
            value["weapon"] = d.string("weapon")?.into();
            value["ammo"] = d.string("ammo")?.into();
            value["projectile"] = projectile(d)?;
        }
        _ => anyhow::bail!("Invalid TES3MP attack type {kind}"),
    }
    // Success and hit are separate bits. Only hit carries the impact point.
    if value["hit"] == true {
        value["damage"] = d.float("damage")?.into();
        value["block"] = d.flag("block")?.into();
        value["knockdown"] = d.flag("knockdown")?.into();
        value["weapon_enchantment"] = d.flag("weapon_enchantment")?.into();
        if kind == 1 {
            value["ammo_enchantment"] = d.flag("ammo_enchantment")?.into();
        }
        value["impact"] = json!(d.array("impact", 3, |d, _| d.float_component())?);
    }
    Ok(value)
}

pub(super) fn cast(d: &mut Decoder<'_>, player: bool) -> Result<Value> {
    let target = d.field("target", Decoder::subject)?;
    let kind = d.u8("cast_type")?;
    let mut value = json!({"target": target, "cast_type": kind});
    if kind == 1 {
        value["item"] = d.string("item")?.into();
    } else {
        value["pressed"] = d.flag("pressed")?.into();
        value["success"] = d.flag("success")?.into();
        value["instant"] = d.flag("instant")?.into();
        value["spell"] = d.string("spell")?.into();
    }
    value["has_projectile"] = d.flag("has_projectile")?.into();
    if value["has_projectile"] == true {
        value["projectile"] = projectile(d)?;
        // Only PacketPlayerCast appends these uncompressed transforms.
        if player {
            value["position"] = json!(d.record::<Position, 24>("position", false)?);
            value["direction"] = json!(d.record::<Position, 24>("direction", false)?);
        }
    }
    Ok(value)
}

pub(super) fn spells(d: &mut Decoder<'_>) -> Result<Value> {
    let action = d.i32("action")?;
    let count = d.count()?;
    let spells = d.array("spells", count, |d, _| {
        // Timestamps are in-game days and hours. Each active effect stores
        // duration and remaining time in seconds. Its argument selects the
        // affected attribute or skill (ESM::ActiveSpells).
        let mut spell = json!({
            "id": d.string("id")?,
            "stacking": d.flag("stacking")?,
            "day": d.i32("day")?,
            "hour": d.double("hour")?,
            "name": d.string("name")?,
            "caster": d.field("caster", Decoder::subject)?
        });
        let n = d.u32("effect_count")? as usize;
        ensure!(n <= 20, "Too many TES3MP active effects");
        spell["effect_count"] = n.into();
        spell["effects"] = json!(d.array("effects", n, |d, _| Ok(json!({
            "effect_id": d.i32("effect_id")?,
            "arg": d.i32("arg")?,
            "magnitude": d.float("magnitude")?,
            "duration": d.float("duration")?,
            "remaining": d.float("remaining")?
        })))?);
        Ok(spell)
    })?;
    Ok(json!({"action": action, "count": count, "spells": spells}))
}
