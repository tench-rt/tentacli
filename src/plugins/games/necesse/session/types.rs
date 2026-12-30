use super::super::decode::Decoder;

// WorldSettings.setupContentPacket. Day and night modifiers are clock
// multipliers, separate from the real-time lifetime of a dropped item.
pub(in super::super) fn settings(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.flag("cheats")?;
    d.u8("difficulty")?;
    d.u8("death_penalty")?;
    d.u8("raid_frequency")?;
    for key in [
        "survival",
        "hunger",
        "disable_mob_spawns",
        "forced_pvp",
        "outside_characters",
        "creative",
        "disable_mob_ai",
        "settlers_can_die",
    ] {
        d.flag(key)?;
    }
    d.f32("day_speed")?;
    d.f32("night_speed")?;
    d.i32("dropped_item_minutes")?;
    d.flag("unload_settlements")?;
    d.i32("settlements_per_player")?;
    d.i32("settlers_per_settlement")?;
    Ok(())
}
