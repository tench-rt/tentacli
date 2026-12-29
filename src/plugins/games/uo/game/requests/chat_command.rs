use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(f, language: fixed(4));
    // The 16-bit character after the language tag selects the chat operation. For example,
    // 0x61 is channel text and 0x65 is a private message.
    let command = f.u16("command")?;
    f.label(
        "command",
        match command {
            0x41 => "CHANGE_PASSWORD",
            0x43 => "LEAVE_CHANNEL",
            0x61 => "CHANNEL_MESSAGE",
            0x62 => "JOIN_CHANNEL",
            0x63 => "CREATE_CHANNEL",
            0x65 => "PRIVATE_MESSAGE",
            0x7A => "EMOTE",
            _ => "UNKNOWN",
        },
    );
    if f.reading() && matches!(command, 0x41 | 0x62 | 0x63) {
        // Password changes, joining and creating channels may include a password.
        f.secret("arguments", f.rest().len())?;
    } else {
        f.remainder_text("arguments", Text::Big)?;
    }
    Ok(())
}
