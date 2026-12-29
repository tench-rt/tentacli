use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::types::{Live, Phase};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;
use crate::plugins::games::terraria::player;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The server assigns a player slot even to an observer. The following
    // boolean is stored in Connection.ServerSpecialFlags[2] by the PC client.
    slot: u8,
    special_flag: u8,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_WORLD_DATA)]
#[opcode(U8(Opcode::REQUEST_WORLD_DATA))]
#[bw(little)]
struct RequestWorldData;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let info = Incoming::unpack(packet)?;
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        if !matches!(live.phase, Phase::Hello | Phase::Password) {
            return Ok(vec![]);
        }
        live.phase = Phase::World(info.slot);
        // Vanilla creates empty equipment on the server. No local character,
        // inventory files or persistent client UUID are needed for direct IP.
        Ok(vec![HandlerOutput::Packets(vec![
            player::identity(info.slot, &live.config)?,
            player::life(info.slot)?,
            RequestWorldData.pack()?,
        ])])
    }
}
