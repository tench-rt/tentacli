//! Game network data (GND) is an inline typed map. String keys travel as
//! Java hashes, so display the original hash instead of guessing its name.
use super::{catalog, combat, decode::Decoder, inventory, social};
use anyhow::{Result, ensure};

pub(super) fn map(d: &mut Decoder<'_>) -> Result<()> {
    entries(d, 0)
}

fn entries(d: &mut Decoder<'_>, depth: u8) -> Result<()> {
    let n = d.u16("attribute_count")?;
    d.list("attributes", n.into(), |d, _| {
        d.i32("key_hash")?;
        value(d, depth)
    })
}

fn value(d: &mut Decoder<'_>, depth: u8) -> Result<()> {
    // Local guard against deeply recursive maps and arrays.
    ensure!(depth < 12, "Too many nested GND values");
    match d.registry("kind", catalog::GND)? {
        0 => {}
        1 => {
            d.flag("value")?;
        }
        2 => {
            d.i8("value")?;
        }
        3 => {
            d.i16("value")?;
        }
        4 | 13 => {
            d.i32("value")?;
        }
        5 => {
            d.i64("value")?;
        }
        6 => {
            d.f32("value")?;
        }
        7 => {
            d.f64("value")?;
        }
        8 => {
            d.string("value")?;
        }
        9 => entries(d, depth + 1)?,
        10 | 19 => {
            let n = d.u16("size")?;
            d.list("values", n.into(), |d, _| value(d, depth + 1))?;
        }
        11 => {
            d.u16("enchantment_offset_id")?;
        }
        12 => inventory::types::inventory(d)?,
        14 => combat::types::damage(d)?,
        15 => inventory::types::stack(d)?,
        20 => {
            let n = d.u16("size")?;
            d.values("values", n.into(), |d, k| d.i32(k).map(|_| ()))?;
        }
        21 => {
            let n = d.u16("size")?;
            d.values("values", n.into(), |d, k| d.i64(k).map(|_| ()))?;
        }
        22 => social::types::message(d)?,
        _ => anyhow::bail!("Class-specific GND value"),
    }
    Ok(())
}

// GNDItemMap.writeDirtyPacket includes a presence bit for each key hash.
// The final size is the size of the whole map after applying this delta.
pub(super) fn delta(d: &mut Decoder<'_>) -> Result<()> {
    let n = d.u16("changed_count")?;
    d.list("changes", n.into(), |d, _| {
        d.i32("key_hash")?;
        if d.flag("present")? {
            value(d, 0)?;
        }
        Ok(())
    })?;
    d.u16("map_size")?;
    Ok(())
}
