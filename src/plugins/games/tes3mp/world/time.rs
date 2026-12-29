use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::{SharedContext, prelude::*};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Time {
    guid: u64,
    // PacketWorldTime serializes each field of mwmp::Time independently.
    // Hour is fractional. Time scale is game seconds per real second.
    hour: f32,
    day: i32,
    month: i32,
    year: i32,
    days_passed: i32,
    time_scale: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if packet.content.body.len() == 8 {
            super::super::decode::packet(packet, |_| Ok(serde_json::json!({})))?;
        } else {
            Time::unpack(packet)?;
        }
        Ok(vec![])
    }
}
