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
    // Parent entity whose ordered children are being linked.
    uid: u32,
    // There is no count byte. Each remaining word identifies one child.
    // Child IDs in list order. ENTB later refers to a child by its position.
    #[br(parse_with = binrw::helpers::until_eof, map = |ids: Vec<u32>| List(ids))]
    #[serde(skip_serializing_if = "List::is_empty")]
    bodypart_uids: List<u32>,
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
