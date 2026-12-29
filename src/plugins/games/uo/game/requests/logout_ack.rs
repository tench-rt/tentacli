use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // One status byte completes this form of the logout exchange. Preserve it separately from
    // the serial carried by Disconnect.
    layout!(f, reason: u8);
    Ok(())
}
