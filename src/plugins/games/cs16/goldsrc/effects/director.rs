use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// AMX Mod X util.cpp UTIL_DHudMessage, DRC_CMD_MESSAGE. Screen
// coordinates and durations are little-endian floats here, unlike
// the fixed point TE_TEXTMESSAGE layout. The color is 0x00RRGGBB.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct DirectorText {
    mode: u8,
    color: u32,
    x: f32,
    y: f32,
    fade_in_seconds: f32,
    fade_out_seconds: f32,
    hold_seconds: f32,
    effect_seconds: f32,
    text: Text,
}

// HLTV DRC_CMD_EVENT identifies two camera subjects, not necessarily
// killer and victim. Flags use bits 0-3 for priority, 5 for drama, 6 for
// slow motion and 7 for a close-up.
command_handler!(|d, s| {
    let size = d.number("size", 8)? as usize;
    ensure!(
        size > 0 && size <= d.remaining(),
        "Invalid director command size"
    );
    let command = d.number("command", 8)?;
    let mut row = json!({"size":size,"command":command});
    if command == 2 && size == 9 {
        let primary = d.number("primary_id", 16)?;
        let secondary = d.number("secondary_id", 16)?;
        row["primary_id"] = json!(primary);
        row["secondary_id"] = json!(secondary);
        if primary != 0 {
            row["primary_kind"] = json!(s.kind(primary as u16));
            row["primary_object_id"] = json!(s.id(primary as u16));
        }
        if secondary != 0 {
            row["secondary_kind"] = json!(s.kind(secondary as u16));
            row["secondary_object_id"] = json!(s.id(secondary as u16));
        }
        row["flags"] = json!(d.number("flags", 32)?);
    } else if command == 6 && size >= 31
        // The size includes the command, 29 fixed bytes and the NUL.
        // An unsupported layout must not consume the next service.
        && d.bytes[d.bit / 8 + 29..d.bit / 8 + size - 1].iter().position(|&b| b == 0) == Some(size - 31)
    {
        let mut text = d.value::<DirectorText>()?;
        row.as_object_mut()
            .unwrap()
            .append(text.as_object_mut().unwrap());
    } else {
        row["payload"] = json!(d.raw("payload", size - 1)?);
    }
    Ok(row)
});
