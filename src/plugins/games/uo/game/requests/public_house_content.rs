use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Requests the visibility setting for public house contents. No individual house or item
    // serial is present.
    layout!(f, visible: boolean);
    Ok(())
}
