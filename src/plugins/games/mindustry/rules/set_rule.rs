use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::fields::Text;

// SetRuleCallPacket sends a key and serialized value as two nullable TypeIO strings.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Name of one field in the current Rules object.
    rule: Text,
    // JSON representation of that field. NetClient.setRule reads it using the field type, so
    // a number and a quoted string differ.
    value: Text,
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
