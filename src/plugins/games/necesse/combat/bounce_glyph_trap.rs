use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// The bounce starts at (x,y) in pixels. The server computes velocity from cos and
// sin of the angle in degrees, clockwise from +X on the map.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    mob_uid: i32,
    x: f32,
    y: f32,
    angle: f32,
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
