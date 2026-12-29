use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The first byte requests combat mode or peace. The remaining three bytes are legacy
    // fields, separate from the enabled flag.
    layout!(f, enabled: boolean, reserved: bytes(3));
    Ok(())
}
