use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::VarInt;
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(little)]
struct Ack {
    // PC 1.4.6 MessageBuffer case 165 echoes a server correlation number.
    sequence: VarInt,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CUSTOM_SERVER_ACK)]
#[opcode(U8(Opcode::CUSTOM_SERVER_ACK))]
#[bw(little)]
struct Outgoing(Ack);

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let ack = Ack::unpack(packet)?;
        if context.read().await.get::<super::Live>().is_some() {
            return Ok(vec![HandlerOutput::Packets(vec![Outgoing(ack).pack()?])]);
        }
        Ok(vec![])
    }
}
