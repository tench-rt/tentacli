use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::List;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Slot whose previous bounty list is replaced. A zero count clears the list.
    player: u8,
    bounty_count: u8,
    // Entity IDs of individual targets. Two monsters of the same type can both appear.
    #[br(count = bounty_count, map = |ids: Vec<u32>| List(ids))]
    #[serde(skip_serializing_if = "List::is_empty")]
    target_uids: List<u32>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}
