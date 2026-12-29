use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::Session;

// KICK targets the receiving connection. The host does not need a slot in its body.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if frame::unpack(packet, Incoming::unpack)?.is_some()
            && let Some(session) = context.write().await.get_mut::<Session>()
        {
            session.close("Barony host kicked the observer".into());
        }
        Ok(vec![])
    }
}
