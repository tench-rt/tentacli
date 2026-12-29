use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The serial identifies the stack being picked up. Amount is the requested number of
    // units and can be smaller than the stack.
    layout!(f, serial: serial, amount: u16);
    Ok(())
}
