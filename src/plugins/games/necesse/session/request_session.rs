use super::super::decode::handler;

// An empty request asks for the server-issued session ID after an address change.
handler!(|d| {
    anyhow::ensure!(d.left() == 0, "Unexpected Necesse session request payload");
    Ok(())
});
