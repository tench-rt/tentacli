use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::fields::{Compact, Text};

use super::types::Uid;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // WWServer rewrites live channel forwards to carry the sender's player ID.
    sender_id: i32,
    function_id: u8,
    uid: Uid,
    #[br(if(function_id==0))]
    method: Option<Text>,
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
        let call = Incoming::unpack(packet)?;
        let selector = match call.method {
            Some(name) => PacketOpcode::Text(name.0),
            None => PacketOpcode::U8(call.function_id),
        };
        super::dispatch(packet, context, selector).await
    }
}
