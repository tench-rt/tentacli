use super::super::decode::{Decoder, handler};

// The registry selects the species. Only the instance UID identifies a live mob.
pub(in super::super) fn read(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.i32("level_hash")?;
    let id = d.registry("mob", super::super::catalog::MOB)?;
    d.content("spawn", |d| super::types::spawn(d, Some(id)))?;
    Ok(())
}

handler!(read);
