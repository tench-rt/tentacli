use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // The 0xEF login preamble starts with a 32-bit seed. The older standalone seed exchange
        // ends after this word.
        seed: u32,
        // Each client version component occupies a full big-endian word. The revision is the
        // fourth component.
        major: u32,
        minor: u32,
        build: u32,
        revision: u32
    );
    Ok(())
}
