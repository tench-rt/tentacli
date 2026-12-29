use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// SetUnitStanceCallPacket follows the stance ID with a separate enable byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sync ID of the player issuing this action. The relay supplies it separately from the
    // unit the player controls.
    player_id: i32,
    // Selected unit sync IDs. The count is in IDs, each occupying four bytes.
    count: u16,
    #[br(count = count)]
    unit_ids: Vec<u32>,
    // UnitStance ID to toggle. TypeIO.writeStance reserves 255 for null.
    stance: u8,
    // 1 enables this stance, 0 removes it. The ID itself is unchanged.
    enabled: u8,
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
