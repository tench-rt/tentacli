use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::protocol;

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        // ServUO LogoutAck writes 1 here. This confirms logout, while an outgoing packet with
        // the same tag carries a reason byte.
        f.boolean("status")?;
        Ok(())
    })
}

pub(super) struct Handler {
    pub(super) preview: bool,
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if self.preview {
            return crate::plugins::games::uo::game::preview(packet, context).await;
        }
        inspect(packet)?;
        Ok(vec![HandlerOutput::Requests(vec![Request::Drop(
            super::super::PLUGIN_LABEL,
        )])])
    }
}
