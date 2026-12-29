use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

// SHOP establishes the vendor for subsequent SHPI records. The name
// belongs to this particular shopkeeper, not the shop category.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Vendor entity that owns the following stock list.
    uid: u32,
    // Merchant category used to select the shop interface.
    shop_type: u8,
    name: TailText,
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
