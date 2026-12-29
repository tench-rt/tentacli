use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The object serial selects the tooltip target. A language selector byte precedes the
    // three-byte language code.
    layout!(f, serial: u32, language_id: u8, language: fixed(3));
    Ok(())
}
