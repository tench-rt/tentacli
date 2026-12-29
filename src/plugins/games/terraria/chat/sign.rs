use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A reply supplies the sign slot, tile coordinates, text and player.
    // Bit 0 suppresses opening the editor for an ordinary text update.
    sign_slot: u16,
    tile_x: i16,
    tile_y: i16,
    text: Text,
    player_slot: u8,
    flags: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            if incoming.player_slot < 255 {
                world.participant(Key::Player(incoming.player_slot), row);
            }
            let first = incoming.text.0.lines().next().unwrap_or("").trim();
            row["name"] = if first.is_empty() {
                format!("Sign at ({}, {})", incoming.tile_x, incoming.tile_y)
            } else {
                format!("Sign: {}", first.chars().take(64).collect::<String>())
            }
            .into();
            world.update(Key::Sign(incoming.sign_slot), row);
        })
        .await
    }
}
