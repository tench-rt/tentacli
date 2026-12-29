use super::super::delta::read_delta;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use serde_json::json;
use std::sync::Arc;

// SV_WriteClientdataToMessage stops at the opcode for an HLTV proxy.
// A playing client's state and predicted weapons share one LSB-first
// stream. The optional base is the low byte of a server frame number.
command_handler!(|d, s| {
    if !s.playing {
        return Ok(json!({}));
    }
    let mut row = json!({"player_id":s.local_slot});
    let from = if d.take(1)? != 0 {
        let base = d.number("from", 8)? as u8;
        row["from"] = json!(base);
        Some(base)
    } else {
        None
    };
    let changed = read_delta(d, s, "clientdata_t", "fields")?;
    let mut weapons = Vec::new();
    while d.take(1)? != 0 {
        // The six-bit number indexes weapon_data_t, not an entity slot.
        ensure!(weapons.len() < 64, "Too many client weapons");
        let path = format!("weapons/{}", weapons.len());
        let index = d.number(&format!("{path}/index"), 6)?;
        let fields = read_delta(d, s, "weapon_data_t", &format!("{path}/fields"))?;
        weapons.push(json!({"index":index, "fields":fields}));
    }
    row["weapons"] = json!(weapons);
    row["fields"] = json!(changed);
    let mut fields =
        if let Some(base) = from {
            let Some((_, fields)) = s.client_frames.iter().rev().find(|(seq, _)| {
                *seq as u8 == base && s.sequence > *seq && s.sequence - *seq < 256
            }) else {
                // The bitstream was consumed successfully. Request a full
                // update instead of presenting a position from a stale frame.
                s.client_frames.clear();
                row["missing_base"] = json!(true);
                return Ok(row);
            };
            fields.clone()
        } else {
            Arc::default()
        };
    if !changed.is_empty() {
        Arc::make_mut(&mut fields).extend(changed);
    }
    let previous = s.client_position();
    s.client_frames.push_back((s.sequence, fields));
    if s.client_frames.len() > 64 {
        s.client_frames.pop_front();
    }
    if let Some(position) = s.client_position()
        && Some(position) != previous
    {
        row["position"] = json!(position);
    }
    Ok(row)
});
