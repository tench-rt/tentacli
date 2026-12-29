use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(little)]
struct PlayerLife {
    // Signed HP. A nonpositive life value does not release the player slot.
    player_slot: u8,
    life: i16,
    max_life: i16,
}

pub(crate) fn life(slot: u8) -> anyhow::Result<Packet> {
    Outgoing(PlayerLife {
        player_slot: slot,
        life: 100,
        max_life: 100,
    })
    .pack()
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PLAYER_LIFE)]
#[opcode(U8(Opcode::PLAYER_LIFE))]
#[bw(little)]
struct Outgoing(PlayerLife);

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = PlayerLife::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            row["dead"] = (incoming.life <= 0).into();
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
