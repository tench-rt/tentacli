use super::super::decode::handler;

handler!(|d| {
    d.i32("level_hash")?;
    d.registry("projectile", super::super::catalog::PROJECTILE)?;
    d.content("spawn", |d| {
        d.i32("projectile_uid")?;
        // Modifiers have class-specific bodies without a length prefix.
        let n = d.u16("modifier_count")?;
        d.list("modifiers", n.into(), |d, _| {
            match d.u16("modifier_id")? {
                0 => {
                    d.f32("resilience_gain")?;
                    d.flag("already_gained")?;
                }
                1 => {} // CryoCannonBullet has no extra spawn fields.
                _ => anyhow::bail!("Unknown Necesse projectile modifier"),
            }
            Ok(())
        })?;
        super::types::position(d)?;
        d.f32("speed")?;
        d.i32("range")?;
        d.i16("knockback")?;
        d.i32("owner_uid")?;
        d.group("attack", super::super::combat::types::damage)?;
        if d.flag("has_hitbox")? {
            d.i32("hitbox_uid")?;
        }
        d.i32("hits")?;
        // MobHitCooldowns records signed time left relative to world time.
        let n = d.u16("cooldown_count")?;
        d.list("cooldowns", n.into(), |d, _| {
            d.i32("mob_uid")?;
            d.i32("remaining_ms")?;
            Ok(())
        })?;
        let n = d.u16("object_hit_count")?;
        d.list("object_hits", n.into(), |d, _| {
            d.i32("tile_x")?;
            d.i32("tile_y")?;
            Ok(())
        })?;
        Ok(())
    })?;
    Ok(())
});
