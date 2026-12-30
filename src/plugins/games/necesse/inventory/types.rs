use super::super::{catalog, decode::Decoder};
use anyhow::Result;

// An InventoryItem can be inline or length-delimited depending on the
// containing packet. -1 is an empty stack even in a slot delta.
pub(in super::super) fn stack(d: &mut Decoder<'_>) -> Result<()> {
    optional_stack(d).map(|_| ())
}

pub(in super::super) fn optional_stack(d: &mut Decoder<'_>) -> Result<bool> {
    let id = d.i16("item_id")?;
    if id != -1 {
        if let Some(item) = catalog::ITEM.get(id as u16 as usize) {
            d.set("item", *item);
        }
        d.i32("amount")?;
        d.flag("locked")?;
        d.blob("attributes_bytes")?;
    }
    Ok(id != -1)
}

pub(in super::super) fn inventory(d: &mut Decoder<'_>) -> Result<()> {
    let n = d.u16("size")?;
    d.sparse("slots", n.into(), |d, i| {
        d.set("slot_index", i);
        stack(d)
    })
}

pub(in super::super) fn player(d: &mut Decoder<'_>) -> Result<()> {
    d.group("drag", inventory)?;
    d.group("main", inventory)?;
    let sets = d.u16("sets")?;
    for key in ["armor", "cosmetic", "trinkets", "equipment"] {
        d.list(key, sets.into(), |d, _| {
            inventory(d)?;
            let n = d.u16("proxy_count")?;
            d.list("proxies", n.into(), |d, _| {
                d.u16("inventory_slot")?;
                d.u16("other_set")?;
                Ok(())
            })
        })?;
    }
    d.u8("selected_set")?;
    for key in ["trash", "cloud", "party"] {
        d.group(key, inventory)?;
    }
    Ok(())
}
