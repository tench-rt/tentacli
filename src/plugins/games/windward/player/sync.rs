use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::types::Version;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{data::Data, objects, opcodes::Opcode};

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SYNC_PLAYER_DATA)]
#[opcode(U8(Opcode::SYNC_PLAYER_DATA))]
#[bw(little)]
struct Outgoing {
    // GameClient.SyncPlayerData writes the connection's own player ID.
    player_id: i32,
    data: Version,
}

pub(crate) fn profile(player_id: i32, team: Option<(i32, i32)>) -> anyhow::Result<Packet> {
    let data = match team {
        Some((seed, faction)) => Version::player(seed, faction),
        None => Version::login(true),
    };
    Outgoing { player_id, data }.pack()
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MyPlayer.Sync sends the full tagged profile, including /obs changes.
    player_id: i32,
    data: Data,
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
            super::types::observe(world, incoming.player_id, row);
        })
        .await
    }
}
