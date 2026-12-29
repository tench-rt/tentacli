use super::super::decode::{Decoder, Stat, equipment_item};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

pub(super) fn inventory_item(d: &mut Decoder<'_>) -> Result<Value> {
    let mut item = equipment_item(d, true)?;
    item["soul"] = d.string("soul")?.into();
    Ok(item)
}

pub(super) fn stats<const N: usize, const BYTES: usize>(
    d: &mut Decoder<'_>,
    key: &str,
) -> Result<Value>
where
    [Stat; N]: serde::Serialize,
{
    let full = d.flag("full")?;
    if full {
        // The entire C++ array is sent in one BitStream::Write.
        return Ok(json!({"full": true,(key):d.record::<[Stat;N], BYTES>(key, false)?}));
    }
    let count = d.count()?;
    let records = d.array(key, count, |d, _| {
        let index = d.u8("index")? as usize;
        ensure!(index < N, "Invalid TES3MP {key} index");
        Ok(json!({"index": index, "stat": d.record::<Stat, 20>("stat", false)?}))
    })?;
    Ok(json!({"full": false, "count": count,(key):records}))
}
