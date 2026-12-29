use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::VarInt;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // BestiaryUnlockType is Kill, Sight or Chat. Only Kill includes the
    // total. It uses a seven-bit integer, not a fixed-width counter.
    unlock: u8,
    npc_type: i16,
    #[br(if(unlock == 0))]
    kills: Option<VarInt>,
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
        row["species"] = catalog::npc(msg.npc_type).into();
        row["opcode_meaning"] = ["Kill count", "Sight", "Conversation"]
            .get(msg.unlock as usize)
            .copied()
            .unwrap_or("Bestiary")
            .into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}
