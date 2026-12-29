use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::fields::Text;

// LabelCallPacket3 adds display flags after the world coordinates.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Null removes an earlier label with the same ID (UI.showLabel).
    message: Text,
    // Local replacement key. -1 creates a separate label on each call.
    label: i32,
    // Seconds on the simulation clock. WorldLabelComp subtracts Time.delta / 60. A negative
    // duration disables expiry.
    duration: f32,
    // Map position in world units. The label follows the world when the camera moves.
    x: f32,
    y: f32,
    // UI.showLabel uses the low byte. Bits 0..4 select background, outline, left alignment,
    // right alignment and autoscaling (WorldLabelComp).
    flags: i32,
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
