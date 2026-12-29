use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::NetworkText;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Floating localized text, anchored at a pixel position rather than
    // an entity ID. No attacker or victim can be inferred from proximity.
    x: f32,
    y: f32,
    color: [u8; 3],
    message: NetworkText,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let msg = Incoming::unpack(packet)?;
        let mut row = serde_json::to_value(&msg)?;
        row["text"] = msg.message.display().into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}
