use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Index from the login server list. ClassicUO writes the high byte as zero before the
    // chosen shard index.
    layout!(f, index: u16);
    Ok(())
}
