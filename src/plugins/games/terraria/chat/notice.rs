use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::NetworkText;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // SmartTextMessage is a multiline notification. The signed pixel
    // wrap width follows the complete substitution tree.
    color: [u8; 3],
    message: NetworkText,
    width: i16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        let mut row = serde_json::to_value(&incoming)?;
        row["text"] = incoming.message.display().into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}
