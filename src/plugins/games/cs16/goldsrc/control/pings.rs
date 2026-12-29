use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Each record packs a zero-based slot, round-trip milliseconds and loss percent.
command_handler!(|d, s| {
    let mut players = Vec::new();
    while d.take(1)? != 0 {
        let path = format!("players/{}", players.len());
        let slot = d.number(&format!("{path}/slot"), 5)?;
        let ping = d.number(&format!("{path}/ping_ms"), 12)?;
        let loss = d.number(&format!("{path}/loss_percent"), 7)?;
        players.push(json!({
            "slot": slot,
            "player_id": slot + 1,
            "ping_ms": ping,
            "loss_percent": loss,
            "kind": "Player",
            "object_id": s.id(slot as u16 + 1)
        }));
    }
    Ok(json!({"players":players}))
});
