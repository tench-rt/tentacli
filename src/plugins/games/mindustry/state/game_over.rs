use anyhow::Result;
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Winner {
    // ID of the winning team. This is separate from the local player team in the last
    // snapshot.
    team: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        Winner::unpack(packet)?;
        Ok(vec![])
    }
}
