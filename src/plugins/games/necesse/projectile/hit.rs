use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// The coordinates identify the attack origin in world pixels.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    projectile_uid: i32,
    mob_uid: i32,
    from_x: f32,
    from_y: f32,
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
