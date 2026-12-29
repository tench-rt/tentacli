use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The index selects a tip in the local sequence. The final byte specifies the type of
    // navigation requested.
    layout!(f, index: u16, kind: u8);
    Ok(())
}
