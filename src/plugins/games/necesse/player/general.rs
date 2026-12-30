use super::super::decode::{Decoder, handler};

// The server slot is also the player mob ID. The character ID survives reconnects.
pub(in super::super) fn read(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.u8("slot")?;
    d.private_id("auth_redacted")?;
    d.i32("character_id")?;
    d.group("level", super::super::level::types::identifier)?;
    d.flag("pvp")?;
    if d.flag("dead")? {
        d.i32("respawn_ms")?;
    }
    d.flag("spawned")?;
    if d.flag("invulnerable")? {
        d.i32("protection_ms")?;
    }
    d.i16("team")?;
    d.string("name")?;
    d.content("spawn", |d| super::super::mob::types::spawn(d, None))?;
    d.content("relationship", super::super::social::types::relationship)?;
    d.content("dlc", |d| {
        d.u8("slot")?;
        let n = d.u32("count")?;
        d.values("installed", n as usize, |d, k| d.i32(k).map(|_| ()))
    })?;
    Ok(())
}

handler!(read);
