use super::super::decode::handler;

// Slot 255 means the connection itself was refused before assignment.
handler!(|d| {
    d.u8("slot")?;
    // PacketDisconnect.Code is a zero-based ordinal. Missing Client is also
    // the normal response to a request for an unoccupied slot.
    let code = d.u8("code")?;
    let reasons = [
        "Unspecified",
        "Internal error",
        "Kicked",
        "Client not responding",
        "Server stopped",
        "Server error",
        "Client error",
        "Wrong password",
        "Missing client",
        "Client banned",
        "Wrong game version (expected Necesse 1.4.1)",
        "Already connected",
        "Server full",
        "Client disconnected",
        "Missing character appearance",
        "Network error",
        "State mismatch",
        "Invite only",
        "Friends only",
        "Server message",
    ];
    if let Some(reason) = reasons.get(code as usize) {
        d.set("reason", *reason);
    }
    d.content("detail", |d| {
        if d.left() > 0 {
            match code {
                2 | 13 | 15 => {
                    d.string("message")?;
                }
                7 => {
                    d.i64("world_id")?;
                }
                19 => super::super::social::types::message(d)?,
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok(())
});
