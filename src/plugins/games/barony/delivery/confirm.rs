use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::Session;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Confirmation {
    // Slot acknowledging receipt of the original SAFE envelope.
    player: u8,
    // Copied from SAFE. A matching GOTP retires the outstanding retransmission.
    sequence: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if let Some(receipt) = frame::unpack(packet, Confirmation::unpack)?
            // The host acknowledges our stream with bare GOTP only.
            && !frame::reliable(&packet.metadata.opcode)
            && receipt.player == 0
            && let Some(session) = context.write().await.get_mut::<Session>()
        {
            session.confirm(receipt.sequence);
        }
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Confirmation::unpack)?;
    Ok(())
}
