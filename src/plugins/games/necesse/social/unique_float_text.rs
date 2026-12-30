use super::super::decode::handler;

// Floating text uses level pixels. An optional tag replaces other text of the same kind.
handler!(|d| {
    d.i32("x")?;
    d.i32("y")?;
    d.group("message", super::types::message)?;
    if d.flag("has_kind")? {
        d.string("kind")?;
    }
    d.i32("hover_ms")?;
    Ok(())
});
