use super::super::decode::handler;

// The desktop client reports its installed DLC separately from the world registry.
handler!(|d| {
    anyhow::ensure!(d.left() == 0, "Unexpected DLC request payload");
    Ok(())
});
