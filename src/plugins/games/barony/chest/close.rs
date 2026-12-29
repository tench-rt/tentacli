use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// The server's CCLS has no body. A client closing a chest sends its slot.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    // Lobby slot leaving the current container. The open chest supplies the target.
    player: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}
