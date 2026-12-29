use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::PaddedText;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Lobby slot whose character selection changed.
    player: u8,
    // NUL-padded display name. The next word starts after all 32 bytes.
    name: PaddedText<32>,
    // Class and sex use full words in PLYR and one byte each in the host JOIN.
    class: u32,
    sex: u32,
    // MainMenu.cpp reads race from bits 0..7 and the appearance variant from bits 8..15.
    race_and_appearance: u32,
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
    frame::unpack(packet, Incoming::unpack)?;
    Ok(())
}
