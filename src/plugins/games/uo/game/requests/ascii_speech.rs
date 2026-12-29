use crate::plugins::games::uo::inspection::labels::speech;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields, opcode: u8) -> anyhow::Result<()> {
    // The first byte selects the speech channel. Client speech omits the speaker serial and
    // body sent in a server broadcast.
    let kind = f.u8("message_type")?;
    if let Some(label) = speech(kind.into()) {
        f.label("message_type", label);
    }
    match kind {
        // The acknowledgement variant has no normal hue, font or terminated message.
        0x20 => layout!(f, acknowledgement: tail),
        _ => layout!(f, hue: hue, font: font(opcode), text: terminated(Text::Utf8)),
    }
    Ok(())
}
