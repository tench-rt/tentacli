use super::super::decode::handler;

// The server pairs a performance sample with its result by this ID.
handler!(|d| {
    d.i32("id")?;
    d.i32("seconds")?;
    d.flag("wait_for_server")?;
    Ok(())
});
