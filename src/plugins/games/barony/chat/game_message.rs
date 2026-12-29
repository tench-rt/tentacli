use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

// net.cpp adds the message-type mask to host messages. The client sends
// its slot and color before the text.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed display color supplied by the host. Keep all four bytes.
    color: u32,
    // Bit mask of message categories used to filter the game log.
    message_type: u32,
    message: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    // Lobby slot supplying the text. Outgoing MSGS omits the host category word.
    player: u8,
    color: u32,
    // At least one character and its NUL terminator.
    #[br(assert(message.len() >= 2))]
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

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}
