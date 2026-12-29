use anyhow::Result;
use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Framework;

// FrameworkMessage.Ping carries the request ID before its isReply byte.
// Echo a request once and ignore the matching reply.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ping {
    // Arc probe number for matching a request with its reply.
    id: i32,
    // Zero requests an echo. Nonzero identifies a response and prevents an echo loop.
    reply: u8,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PING)]
#[opcode(U16(Framework::PING))]
#[bw(big)]
struct Pong {
    // Copy the incoming probe number unchanged.
    id: i32,
    // Set to 1 in the response. Arc keeps the same opcode for both directions.
    reply: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let ping = Ping::unpack(packet)?;
        if ping.reply == 0 {
            return Ok(vec![HandlerOutput::Packets(vec![
                Pong {
                    reply: 1,
                    id: ping.id,
                }
                .pack()?,
            ])]);
        }
        Ok(vec![])
    }
}
