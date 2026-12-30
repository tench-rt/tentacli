use super::super::decode::handler;

// Level-scoped game network data is keyed by the full level identifier.
handler!(|d| {
    d.group("level", super::types::identifier)?;
    d.blob("data_bytes")?;
    Ok(())
});
