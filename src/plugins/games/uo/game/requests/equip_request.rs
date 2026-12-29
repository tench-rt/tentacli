use crate::plugins::games::uo::inspection::labels::LAYERS;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // Item being equipped. The final mobile serial identifies the wearer, which can differ
        // from the sender.
        serial: serial,
        // Equipment slot such as one-handed weapon (1) or helmet (6).
        layer: named_byte(LAYERS),
        mobile: serial
    );
    Ok(())
}
