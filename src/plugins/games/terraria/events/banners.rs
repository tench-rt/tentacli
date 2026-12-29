use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // NetBannersModule.FullState embeds two separately sized arrays,
    // indexed by banner type. Incremental messages address just one type.
    action: u8,
    #[br(if(action == 0))]
    kill_types: Option<u16>,
    #[br(count = kill_types.unwrap_or(0))]
    kills: Vec<i32>,
    #[br(if(action == 0))]
    claim_types: Option<u16>,
    #[br(count = claim_types.unwrap_or(0))]
    claimable: Vec<u16>,
    #[br(if(action != 0))]
    banner: Option<i16>,
    #[br(if(action == 1))]
    kill_count: Option<i32>,
    #[br(if(matches!(action, 2..=4)))]
    count: Option<u16>,
    #[br(if(action == 4))]
    success: Option<u8>,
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
        row["opcode_meaning"] = [
            "Banner totals",
            "Kill count",
            "Available banners",
            "Claim banners",
            "Claim result",
        ]
        .get(msg.action as usize)
        .copied()
        .unwrap_or("Banners")
        .into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}
