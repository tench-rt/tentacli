use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Direction uses bits 0..2 for heading and bit 7 for running. The one-byte sequence pairs
    // a step with its reply. The last word is the movement token.
    layout!(f, direction: direction, sequence: u8, fast_walk_key: u32);
    Ok(())
}
