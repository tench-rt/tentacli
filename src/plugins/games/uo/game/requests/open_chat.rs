use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // ClassicUO.Send_OpenChat writes a zero flag followed by a fixed 62-byte UTF-16BE name
    // slot. The slot holds up to 31 code units.
    layout!(f, flags: u8, name: text(62, Text::Big));
    Ok(())
}
