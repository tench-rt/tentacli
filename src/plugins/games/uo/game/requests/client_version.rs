use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Client build as a null-terminated version string. The 0xEF login seed instead carries
    // four separate numeric components.
    layout!(f, version: terminated(Text::Utf8));
    Ok(())
}
