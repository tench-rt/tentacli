use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The first serial selects the vendor. A two-byte count sizes the list of items offered
    // for sale.
    f.u32("vendor")?;
    let count = f.count("count", 2, "items")?;
    f.list("items", count, |f| {
        // Each entry pairs an item serial with the quantity to sell. Prices are supplied by
        // the vendor.
        layout!(f, serial: u32, amount: u16);
        Ok(())
    })?;
    Ok(())
}
