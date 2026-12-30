use super::super::decode::handler;

// Creative settings use a 16-bit slot even though normal player packets use one byte.
handler!(|d| {
    d.u16("slot")?;
    d.blob("settings_bytes")?;
    Ok(())
});
