use super::super::decode::handler;

// PacketPerformanceResult uses a 32-bit UTF-16 length instead of the usual short.
handler!(|d| {
    d.i32("id")?;
    d.utf16("report", true)?;
    Ok(())
});
