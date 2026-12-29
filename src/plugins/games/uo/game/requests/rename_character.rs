use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The serial identifies the mobile to rename. The proposed name occupies a padded 30-byte
    // slot.
    layout!(f, serial: u32, name: fixed(30));
    Ok(())
}
