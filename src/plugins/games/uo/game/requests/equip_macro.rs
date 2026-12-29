use crate::plugins::games::uo::protocol::Fields;

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // One count byte followed by item serials. The inverse macro identifies layers with
    // two-byte numbers.
    let count = f.count("count", 1, "items")?;
    f.list("items", count, |f| {
        f.u32("serial")?;
        Ok(())
    })?;
    Ok(())
}
