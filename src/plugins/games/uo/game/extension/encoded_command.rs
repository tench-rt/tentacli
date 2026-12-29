use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

fn encoded(f: &mut Fields) -> Result<()> {
    // Serial of the object receiving this encoded operation. The following subcommand selects
    // the argument list.
    f.u32("serial")?;
    let command = f.u16("command")?;
    let name = match command {
        0x02 => "HOUSE_BACKUP",
        0x03 => "HOUSE_RESTORE",
        0x04 => "HOUSE_COMMIT",
        0x05 => "HOUSE_DELETE",
        0x06 => "HOUSE_BUILD",
        0x0A | 0x0F => "HOUSE_ACTION",
        0x0C => "HOUSE_EXIT",
        0x0D => "HOUSE_STAIRS",
        0x0E => "HOUSE_SYNC",
        0x10 => "HOUSE_CLEAR",
        0x12 => "HOUSE_FLOOR",
        0x13 => "HOUSE_ROOF",
        0x14 => "HOUSE_REMOVE_ROOF",
        0x19 => "SET_ABILITY",
        0x1A => "HOUSE_REVERT",
        0x1E => "EQUIP_LAST_WEAPON",
        0x28 => "GUILD_MENU",
        0x32 => "QUEST_MENU",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        0x05 | 0x06 | 0x0D | 0x13 | 0x14 => {
            // Each argument has its own type byte. House placement uses an art ID and signed
            // coordinates relative to the plot.
            layout!(f, graphic_type: u8, graphic: u32, x_type: u8, x: i32, y_type: u8, y: i32);
            // Deletion and roof operations add a typed elevation. Ordinary placement ends
            // with Y.
            if matches!(command, 0x05 | 0x13 | 0x14) {
                layout!(f, z_type: u8, z: i32);
            }
        }
        // A floor selection names the editing level. It is independent of the Z offset used
        // when placing a roof.
        0x12 => layout!(f, level_type: u8, level: u32),
        0x19 => layout!(f, ability_type: u8, ability: u32),
        _ if name == "UNKNOWN" => return f.tail("arguments"),
        _ => {}
    }
    // Some client forms end with one more byte, even with no typed arguments.
    if f.has("terminator") {
        f.u8("terminator")?;
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        encoded(f)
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
