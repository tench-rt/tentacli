use super::super::decode::handler;

// StartCredits has no payload.
handler!(|d| {
    anyhow::ensure!(d.left() == 0, "Unexpected credits payload");
    Ok(())
});
