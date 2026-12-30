use super::super::decode::handler;

// The help form is addressed by its string key.
handler!(|d| {
    d.string("form_key")?;
    Ok(())
});
