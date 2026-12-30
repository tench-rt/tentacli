use super::super::decode::handler;

// Sent until PacketRequestPlayerData has requested the local slot.
handler!(|d| {
    anyhow::ensure!(d.left() == 0, "Unexpected self request payload");
    Ok(())
});
