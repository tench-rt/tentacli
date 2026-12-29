use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(little)]
struct PlayerSpawn {
    player_slot: u8,
    // Bed coordinates in tiles. -1 requests the world's default spawn.
    bed_x: i16,
    bed_y: i16,
    respawn_ticks: i32,
    pve_deaths: i16,
    pvp_deaths: i16,
    team: u8,
    // PlayerSpawnContext: revive, join world, recall, team change.
    reason: u8,
}

pub(crate) fn spawn(slot: u8) -> anyhow::Result<Packet> {
    Outgoing(PlayerSpawn {
        player_slot: slot,
        bed_x: -1,
        bed_y: -1,
        respawn_ticks: 0,
        pve_deaths: 0,
        pvp_deaths: 0,
        team: 0,
        reason: 1,
    })
    .pack()
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PLAYER_SPAWN)]
#[opcode(U8(Opcode::PLAYER_SPAWN))]
#[bw(little)]
struct Outgoing(PlayerSpawn);

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = PlayerSpawn::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            row["dead"] = (incoming.respawn_ticks > 0).into();
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
