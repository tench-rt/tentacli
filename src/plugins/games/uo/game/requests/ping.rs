use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Client round-trip probe. The server echoes the sequence byte and the sender measures
    // the elapsed time locally.
    layout!(f, sequence: u8);
    Ok(())
}
