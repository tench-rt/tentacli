use super::super::decode::{Decoder, handler};

// The content packet describes this character's relationships.
pub(in super::super) fn read(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.u8("slot")?;
    d.content("relationship", super::super::social::types::relationship)?;
    Ok(())
}

handler!(read);
