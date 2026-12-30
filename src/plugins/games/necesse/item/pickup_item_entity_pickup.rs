use super::super::decode::{Decoder, handler};

// The inline stack describes the amount picked up. A partial pickup leaves the
// remaining amount in the world.
pub(in super::super) fn read(d: &mut Decoder<'_>) -> anyhow::Result<()> {
    d.i32("pickup_uid")?;
    d.u8("target_slot")?;
    super::super::inventory::types::stack(d)?;
    d.flag("other_inventory")?;
    super::types::death(d)?;
    Ok(())
}

handler!(read);
