use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::fields::{Compact, Text};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // TcpPlayer.FinishJoiningChannel can reassign orphaned creations to
    // the current host. Only player ships use this ID as a captain.
    creator_id: i32,
    prefab_index: u16,
    uid: u32,
    // TNManager.OnCreateObject loads a path when no prefab table is used.
    #[br(if(prefab_index==u16::MAX))]
    prefab: Option<Text>,
    call_id: u8,
    argument_count: Compact,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let header = Incoming::unpack(packet)?;
        anyhow::ensure!(header.uid <= 0xff_ffff, "Invalid Windward TNObject UID");
        super::dispatch(packet, context, PacketOpcode::U16(header.call_id.into())).await
    }
}
