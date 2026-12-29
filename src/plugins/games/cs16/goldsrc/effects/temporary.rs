use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// AMX Mod X util.cpp UTIL_HudMessage uses signed screen fractions
// scaled by 8192, two RGBA colors and unsigned times in 1/256 second.
// Only the typewriter effect (mode 2) includes an effect duration.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct HudText {
    channel: u8,
    x: i16,
    y: i16,
    mode: u8,
    color: [u8; 4],
    effect_color: [u8; 4],
    fade_in: u16,
    fade_out: u16,
    hold: u16,
    #[br(if(mode == 2))]
    effect_time: Option<u16>,
    text: Text,
}

// HLTV Server::ParseTempEntity lists payload lengths after the effect
// type. The two variable layouts are TE_BSPDECAL and TE_TEXTMESSAGE.
// Reserved types have no safe length, so preserve the undecoded tail.
command_handler!(|d, _s| {
    let effect = d.number("effect", 8)? as usize;
    let mut row = json!({"effect":effect});
    match effect {
        13 => {
            row["origin_and_decal"] = json!(d.raw("origin_and_decal", 8)?);
            let id = d.number("entity_id", 16)?;
            row["entity_id"] = json!(id);
            if id != 0 {
                row["model"] = json!(d.number("model", 16)?);
            }
        }
        29 => {
            let mut text = d.value::<HudText>()?;
            row.as_object_mut()
                .unwrap()
                .append(text.as_object_mut().unwrap());
        }
        _ => {
            let size = match effect {
                0..=31 => [
                    24, 20, 6, 11, 6, 10, 12, 17, 16, 6, 6, 6, 8, 0, 9, 19, 0, 10, 16, 24, 24, 24,
                    10, 11, 16, 19, 0, 12, 16, 0, 19, 17,
                ][effect],
                99..=127 => [
                    2, 10, 14, 12, 14, 9, 5, 17, 13, 24, 9, 17, 7, 10, 19, 19, 12, 7, 7, 9, 16, 18,
                    6, 10, 13, 7, 1, 18, 15,
                ][effect - 99],
                _ => 0,
            };
            ensure!(size > 0, "Unknown temporary entity type {effect}");
            row["payload"] = json!(d.raw("payload", size)?);
        }
    }
    Ok(row)
});
