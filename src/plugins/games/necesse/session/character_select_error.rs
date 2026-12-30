use super::super::decode::handler;

// A refused name or character includes the proposed appearance and a localized error.
handler!(|d| {
    d.group("look", super::super::player::types::look)?;
    d.content("error", super::super::social::types::message)?;
    Ok(())
});
