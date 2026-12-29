use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

// The server echoes an empty Ping. Replying to its reply would create a loop.
#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PING)]
#[opcode(U8(Opcode::PING))]
#[bw(little)]
pub(super) struct Ping;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Ok(vec![])
    }
}
