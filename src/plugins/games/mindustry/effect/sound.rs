use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// SoundCallPacket includes a pan value. Positional sounds use the separate SoundAtCallPacket.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sound registry index on the receiving client.
    sound: u16,
    // Gain multiplier. NetClient.sound clamps it to 0..8 before master volume.
    volume: f32,
    // Playback rate multiplier, with 1 for the original pitch.
    pitch: f32,
    // Stereo position. -1 is left, 0 centered and 1 right.
    pan: f32,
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
