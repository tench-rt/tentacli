use super::super::decode::handler;

// The server requests local achievements. The observer has no player statistics to upload.
handler!(|d| {
    anyhow::ensure!(d.left() == 0, "Unexpected client stats request payload");
    Ok(())
});
