use super::super::decode::handler;

// The ordinal distinguishes the settlement list, recruitment request and
// recruitment response.
handler!(|d| {
    d.u8("action")?;
    d.blob("update_bytes")?;
    Ok(())
});
