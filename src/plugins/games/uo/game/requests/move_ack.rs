use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Client 0x22 requests a resync. ServUO.Resynchronize ignores both bytes.
    // In the opposite direction the same offsets carry sequence and notoriety.
    layout!(f, reserved: u16);
    Ok(())
}
