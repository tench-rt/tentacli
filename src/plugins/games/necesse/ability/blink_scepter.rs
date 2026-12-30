use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// The direction vector is scaled by the blink range in world pixels.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    mob_uid: i32,
    dir_x: f32,
    dir_y: f32,
    range: f32,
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
