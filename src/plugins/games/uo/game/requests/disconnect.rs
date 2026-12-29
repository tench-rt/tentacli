use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Legacy client disconnect carries a four-byte serial. It has no reason string or
    // variable-length body.
    layout!(f, serial: u32);
    Ok(())
}
