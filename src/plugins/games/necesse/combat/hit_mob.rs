use super::super::decode::handler;

// The server sends HitMob before applying damage and consuming resilience.
handler!(|d| {
    d.i32("mob_uid")?;
    d.record::<super::super::mob::types::Position>("position")?;
    d.i32("health_before")?;
    d.content("hit", |d| {
        super::types::damage_type(d)?;
        d.i32("damage")?;
        d.f32("knockback_x")?;
        d.f32("knockback_y")?;
        d.f32("knockback_amount")?;
        d.flag("critical")?;
        d.extension(|d| {
            super::super::gnd::map(d)?;
            d.flag("show_damage")?;
            d.flag("play_sound")?;
            d.flag("prevented")?;
            Ok(())
        });
        Ok(())
    })?;
    d.i32("attacker_uid")?;
    Ok(())
});
