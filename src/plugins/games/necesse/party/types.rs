use super::super::decode::Decoder;
use anyhow::Result;

pub(super) fn policy(d: &mut Decoder<'_>) -> Result<()> {
    // Five policies fit in the low three bits of the flag byte.
    let id = d.bits("policy_id", 3)?;
    if let Some(name) = ["Always", "In combat", "Same as me", "On hotkey", "Never"].get(id as usize)
    {
        d.set("policy", *name);
    }
    Ok(())
}
