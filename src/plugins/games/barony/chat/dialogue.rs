use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

// The dialogue type belongs to WorldTooltipDialogue, not a monster type.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Entity above which the client displays the speech bubble.
    uid: u32,
    // WorldTooltipDialogue selector that controls how this line is presented.
    dialogue_type: u8,
    message: TailText,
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
