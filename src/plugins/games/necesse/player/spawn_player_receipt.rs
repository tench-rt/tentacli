use super::super::decode::handler;

// A set bit asks the client to repeat its spawn confirmation. A clear bit acknowledges it.
handler!(|d| {
    d.flag("request")?;
    Ok(())
});
