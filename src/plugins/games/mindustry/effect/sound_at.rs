use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// SoundAtCallPacket writes world coordinates before volume and pitch.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sound registry index on the receiving client.
    sound: u16,
    // World-space source. The client calculates stereo position from the listener.
    x: f32,
    y: f32,
    // Gain multiplier. NetClient.soundAt clamps it to 0..4.
    volume: f32,
    // Playback rate multiplier, with 1 for the original pitch.
    pitch: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}
