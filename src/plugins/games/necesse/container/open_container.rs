use super::super::decode::handler;

// The seed identifies this opening of a container, including shops.
handler!(|d| {
    d.u16("container_id")?;
    d.i32("seed")?;
    d.blob("content_bytes")?;
    Ok(())
});
