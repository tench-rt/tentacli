use crate::plugins::games::uo::protocol::Fields;

// One count byte followed by 16-bit equipment layer IDs. The server resolves each layer
// against the current wearer.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    let count = f.count("count", 1, "items")?;
    f.list("items", count, |f| {
        f.u16("layer")?;
        Ok(())
    })?;
    Ok(())
}
