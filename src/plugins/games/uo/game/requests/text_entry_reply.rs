use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The serial and two byte-sized IDs identify the prompt. The accepted flag distinguishes
    // cancellation from submitting empty text.
    layout!(f, serial: u32, parent: u8, button: u8, accepted: boolean);
    // The reply length precedes the text, including its terminating zero.
    f.sized_text("text", Text::Utf8, false, true)?;
    Ok(())
}
