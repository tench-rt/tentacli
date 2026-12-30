use super::super::decode::{Decoder, handler};

// The pickup UID belongs to the entity in the world. The item ID can repeat.
pub(in super::super) fn read(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.i32("level_hash")?;
    let kind = d.registry("pickup", super::super::catalog::PICKUP)?;
    d.content("spawn", |d| {
        d.i32("pickup_uid")?;
        d.record::<super::super::mob::types::Position>("position")?;
        d.private_id("reservation_redacted")?;
        d.i64("spawn_ms")?;
        d.i32("cooldown_ms")?;
        d.f32("sinking")?;
        super::types::target(d)?;
        // Only item and questitem have an inventory stack and vertical motion.
        if kind <= 1 {
            d.f32("height")?;
            d.f32("vertical_velocity")?;
            super::types::death(d)?;
            d.content("stack", super::super::inventory::types::stack)?;
            d.flag("light_beam")?;
        }
        Ok(())
    })?;
    Ok(())
}

handler!(read);
