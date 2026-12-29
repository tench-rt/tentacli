use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

// Orion messages carry commands for the client and its plugins. Decoding a
// command never executes it or modifies the session.
fn orion(f: &mut Fields) -> Result<()> {
    let command = f.u16("command")?;
    let name = match command {
        50 => "FEATURES",
        51 => "IGNORE_TILES",
        52 => "VERSION",
        100 => "CLOSE_GUMP",
        101 => "SELECT_MENU",
        102 => "CAST_SPELL",
        103 => "USE_SKILL",
        104 => "DRAW_STATUS_BAR",
        105 => "CLOSE_STATUS_BAR",
        106 => "CHECK_TRADE",
        107 => "CLOSE_TRADE",
        108 => "UNICODE_SPEECH",
        109 => "RENAME_MOUNT",
        110 => "RECONNECT",
        111 => "PLAY_MACRO",
        112 => "MOVE_PAPERDOLL",
        113 => "USE_ABILITY",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        50 => layout!(f, features: mask(4, &[])),
        51 => {
            // The first count covers individual art IDs. A second count sizes a separate list
            // of first/last ID pairs.
            let count = f.count("tile_count", 2, "tiles")?;
            f.list("tiles", count, |f| {
                f.u16("graphic")?;
                Ok(())
            })?;
            let count = f.count("range_count", 2, "ranges")?;
            f.list("ranges", count, |f| {
                layout!(f, first: u16, last: u16);
                Ok(())
            })?;
        }
        52 if f.has("version") => layout!(f, version: u32),
        52 | 110 => {}
        100 => layout!(f, serial: u32, gump: u32, all: boolean),
        101 => layout!(f, serial: u32, menu: u32, index: u32),
        102 => layout!(f, spell: u32),
        103 => layout!(f, skill: u32),
        104 => layout!(f, serial: u32, x: i32, y: i32, minimized: boolean),
        105 => layout!(f, serial: u32),
        106 => layout!(f, trade: u32, accepted: boolean),
        107 => layout!(f, trade: u32),
        // The displayed text is UTF-16LE after its hue. The adjacent name form switches to
        // UTF-8 after a serial.
        108 => layout!(f, hue: u16, text: remainder_text(Text::Little)),
        109 => layout!(f, serial: u32, name: remainder_text(Text::Utf8)),
        111 => {
            // Each macro step is two independently terminated UTF-8 strings. An empty
            // parameter still consumes its terminator.
            let count = f.count("count", 2, "steps")?;
            f.list("steps", count, |f| {
                layout!(f, name: terminated(Text::Utf8), parameter: terminated(Text::Utf8));
                Ok(())
            })?;
        }
        112 => layout!(f, serial: u32, x: i32, y: i32),
        113 => layout!(f, ability: u8),
        _ => f.tail("message")?,
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        orion(f)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
