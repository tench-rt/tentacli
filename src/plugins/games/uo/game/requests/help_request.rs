use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // ClassicUO.Send_HelpRequest reserves the entire 257-byte body. The separate help queue
    // messages carry the support call details.
    layout!(f, reserved: reserved(257));
    Ok(())
}
