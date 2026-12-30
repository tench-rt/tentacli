use super::super::decode::handler;

// The buff registry ID selects the decoder for the ability payload.
handler!(|d| {
    d.u8("slot")?;
    d.registry("buff", super::super::catalog::BUFF)?;
    d.blob("ability_bytes")?;
    Ok(())
});
