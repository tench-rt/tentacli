use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::fields::Text;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Temporary screen-space message. This overload has no replacement ID.
    message: Text,
    // Time before removal in seconds, passed to Arc Actions.delay.
    duration: f32,
    // Arc Align bit mask for the anchor on screen. Horizontal and vertical flags can be
    // combined.
    align: i32,
    // UI padding in top, left, bottom, right order, relative to the selected anchor.
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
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
