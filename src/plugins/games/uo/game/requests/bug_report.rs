use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Four bytes for the language tag, then a numeric category. The report occupies the
    // remaining UTF-16BE code units.
    layout!(f, language: fixed(4), category: u16, text: remainder_text(Text::Big));
    Ok(())
}
