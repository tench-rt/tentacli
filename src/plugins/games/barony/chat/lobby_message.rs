use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LobbyMessage {
    // Packed text color for the lobby. Unlike in-game MSGS, the text follows immediately.
    color: u32,
    // The remaining C string includes any speaker label supplied by the sender.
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
        frame::unpack(packet, LobbyMessage::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, LobbyMessage::unpack)?;
    Ok(())
}
