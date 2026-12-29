use anyhow::{Result, ensure};
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

fn packet_list(f: &mut Fields, version: [u8; 4]) -> Result<()> {
    // Each embedded world item includes its own 0xF3 tag, unlike the outer opcode.
    let count = f.u16("count")?;
    f.list("items", count.into(), |f| {
        ensure!(
            f.u8("opcode")? == Opcode::WORLD_ITEM_SA,
            "Expected 0xF3 in packet list"
        );
        layout!(
            f,
            // The embedded 0xF3 has its own count word, normally one. The outer count
            // controls iteration.
            count: u16,
            // The object type affects graphic interpretation. 0 item, 2 multi-tile structure,
            // 3 damageable object.
            object_type: u8,
            serial: u32,
            graphic: u16,
            // Client art offset associated with the base graphic. The two quantity words that
            // follow describe the same placement.
            graphic_offset: u8,
            amount: u16,
            amount_copy: u16,
            // Absolute tile position and signed elevation. Light identifies the light source
            // associated with this artwork.
            x: u16,
            y: u16,
            z: i8,
            light: u8,
            hue: u16,
            // World item flags include movable (0x20) and hidden (0x80).
            flags: u8
        );
        // From 7.0.9.0 each entry has an extra reserved word before the next 0xF3 tag.
        if version >= [7, 0, 9, 0] {
            f.u16("reserved")?;
        }
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| packet_list(f, config.game.version))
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
