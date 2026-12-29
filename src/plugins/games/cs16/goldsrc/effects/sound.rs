use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// SV_BuildSoundMsg packs flags first. Bits 0 and 1 supply volume
// and attenuation, bit 2 widens the sample number, bit 3 supplies pitch
// and bit 4 selects a sentence instead of a precached sound.
command_handler!(|d, s| {
    let flags = d.number("flags", 9)?;
    let mut row = json!({"flags":flags});
    if flags & 1 != 0 {
        row["volume"] = json!(d.number("volume", 8)?);
    }
    if flags & 2 != 0 {
        row["attenuation"] = json!(d.number("attenuation", 8)? as f32 / 64.0);
    }
    row["channel"] = json!(d.number("channel", 3)?);
    let id = d.number("entity_id", 11)? as u16;
    row["entity_id"] = json!(id);
    row["kind"] = json!(s.kind(id));
    let index = d.number("sample", if flags & 4 != 0 { 16 } else { 8 })? as u16;
    row["sample"] = json!(index);
    if flags & 16 == 0 {
        row["sound"] = json!(s.sounds.get(&index));
    }
    // MSG_WriteBitVec3Coord sends presence bits before the three coordinates.
    // Coordinates have 12 integer bits and three fractional bits (1/8 unit).
    let axes = d.take(3)?;
    let mut position = [0.0f32; 3];
    for (i, axis) in position.iter_mut().enumerate() {
        if axes & (1 << i) == 0 {
            continue;
        }
        let start = d.bit;
        let flags = d.take(2)?;
        if flags != 0 {
            let negative = d.take(1)? != 0;
            if flags & 1 != 0 {
                *axis = d.take(12)? as f32;
            }
            if flags & 2 != 0 {
                *axis += d.take(3)? as f32 / 8.0;
            }
            if negative {
                *axis = -*axis;
            }
        }
        d.mark(&format!("position/{i}"), start);
    }
    row["position"] = json!(position);
    if flags & 8 != 0 {
        row["pitch"] = json!(d.number("pitch", 8)?);
    }
    Ok(row)
});
