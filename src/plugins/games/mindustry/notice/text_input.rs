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
    // Request key echoed with the submitted text or cancellation.
    id: i32,
    title: Text,
    message: Text,
    // Maximum text length enforced by the input widget. The following string has its own byte
    // count.
    length: i32,
    // Initial contents of the edit box.
    default_text: Text,
    // Restrict the UI to numeric entry. This overload defaults to disallowing empty input.
    numeric: u8,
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
