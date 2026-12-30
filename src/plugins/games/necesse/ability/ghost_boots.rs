use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// This impulse targets a player slot, unlike the mob UID used by ForceOfWind.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    slot: u8,
    dir_x: f32,
    dir_y: f32,
    strength: f32,
}

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: crate::client::SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        Ok(Vec::new())
    }
}
