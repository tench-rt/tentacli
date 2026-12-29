use crate::plugins::games::uo::protocol::Fields;

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // ClassicUO writes 0xEDEDEDED before a selector byte, 4 for status or 5 for skills. The
    // serial after it identifies the queried mobile.
    f.u32("marker")?;
    match f.u8("query")? {
        4 => f.label("query", "Status"),
        5 => f.label("query", "Skills"),
        _ => {}
    }
    f.serial("serial")?;
    Ok(())
}
