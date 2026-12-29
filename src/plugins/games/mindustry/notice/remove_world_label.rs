use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// RemoveWorldLabelCallPacket uses the sync entity ID from WorldLabel.writeSync.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Live Groups.sync key for a label entity. It belongs to a different namespace than the
    // local IDs passed to UI.showLabel.
    object_id: u32,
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
        decode::remove(packet, context, "object_id", "Label", "left").await
    }
}
