use super::super::decode::handler;

// The container seed selects an open instance. Each container assigns its own
// action IDs.
handler!(|d| {
    d.i32("seed")?;
    d.i16("action_id")?;
    d.blob("action_bytes")?;
    Ok(())
});
