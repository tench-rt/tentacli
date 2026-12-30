use super::super::decode::handler;

// Each entry is a DLC registry ID associated with this player slot.
handler!(|d| {
    d.u8("slot")?;
    let n = d.u32("count")?;
    d.values("dlc", n as usize, |d, k| d.i32(k).map(|_| ()))?;
    Ok(())
});
