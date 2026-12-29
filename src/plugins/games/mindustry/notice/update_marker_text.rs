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
    // Map marker receiving new text.
    marker: i32,
    // LExecutor.updateMarkerText applies this string for LMarkerControl.flushText.
    control: u8,
    // True resolves an @key through map locales or the language bundle. False keeps the
    // literal text (MapObjectives.fetchText).
    fetch: u8,
    // Literal caption or lookup key as supplied by the server.
    text: Text,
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
