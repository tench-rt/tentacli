use super::super::decode::handler;

// CloseContainer has no payload and refers to the current container.
handler!(|d| {
    d.set("open", false);
    Ok(())
});
