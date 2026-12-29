use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::VarInt;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Ownership is a temporary reservation, not evidence of pickup. Slot
    // 255 means no player. Both timers use .NET seven-bit integers in ticks.
    item_slot: u16,
    owner_slot: u8,
    reservation_ticks: VarInt,
    delayed_player: u8,
    delay_ticks: VarInt,
    x: f32,
    y: f32,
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
            if incoming.owner_slot != 255 {
                world.participant(Key::Player(incoming.owner_slot), row);
            }
            world.update(Key::Item(incoming.item_slot), row);
        })
        .await
    }
}
