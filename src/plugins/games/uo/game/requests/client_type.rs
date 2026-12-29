use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields, config: &Config) -> anyhow::Result<()> {
    // Before 5.0.9.0 the reader still has a length word here. Later framing consumes it
    // before this handler.
    if config.game.version < [5, 0, 9, 0] {
        f.u16("length")?;
    }
    // ServUO.ClientType skips a 0x0001 marker before the type word (2 Kingdom Reborn, 3
    // Enhanced Client).
    f.marker("client_type_marker", 2)?;
    // Some clients send a 16-bit type followed by the version string.
    if (f.reading() && f.rest().len() > 4) || (!f.reading() && f.has("version")) {
        layout!(f, client_type: u16, version: remainder_text(Text::Utf8));
    } else {
        f.u32("client_type")?;
    }
    Ok(())
}
