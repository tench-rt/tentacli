use super::super::decode::Decoder;
use anyhow::Result;

// HumanLook indices select client-side appearance options. The optional
// shirt and shoe colors are RGB triples, with no alpha channel.
pub(in super::super) fn look(d: &mut Decoder<'_>) -> Result<()> {
    let colors = d.flag("clothing_colors")?;
    for field in [
        "hair",
        "facial_feature",
        "hair_color",
        "skin",
        "eye_shape",
        "eye_color",
    ] {
        d.u8(field)?;
    }
    if colors {
        for field in ["shirt", "shoes"] {
            d.group(field, |d| {
                d.u8("red")?;
                d.u8("green")?;
                d.u8("blue")?;
                Ok(())
            })?;
        }
    }
    Ok(())
}

// PlayerMob.setupPlayerMovementPacket. A player may be using a bed or chair
// on a tile. The input vector that follows is distinct from pixel velocity.
pub(in super::super) fn motion(d: &mut Decoder<'_>) -> Result<()> {
    if d.flag("using_object")? {
        d.i32("tile_x")?;
        d.i32("tile_y")?;
    }
    d.bits("facing", 2)?;
    d.u8("selected_slot")?;
    d.u8("equipment_set")?;
    d.f32("move_x")?;
    d.f32("move_y")?;
    d.flag("auto_open_doors")?;
    d.flag("hotbar_locked")?;
    for key in ["set", "trinket", "mount"] {
        if d.flag(&format!("{key}_active"))? {
            d.i32(&format!("{key}_ability_uid"))?;
        }
    }
    Ok(())
}

// After the common mob header, PlayerMob appends its active effects,
// appearance, all inventory partitions, hunger and health upgrades.
pub(in super::super) fn spawn_details(d: &mut Decoder<'_>) -> Result<()> {
    d.i8("teleport_sequence")?;
    d.flag("inventory_open")?;
    d.flag("creative_menu")?;
    d.u8("hotbar_slot")?;
    d.group("look", look)?;
    d.group("inventory", super::super::inventory::types::player)?;
    d.f32("hunger")?;
    d.flag("creative_god_mode")?;
    d.group("upgrades", |d| {
        // HealthUpgradeManager transmits counts in registration order.
        for key in [
            "demonheart",
            "spiderheart",
            "runicheart",
            "guardianheart",
            "lifeelixir",
            "cryoheart",
            "wardenheart",
            "greaterlifeelixir",
        ] {
            d.u16(key)?;
        }
        Ok(())
    })
}
