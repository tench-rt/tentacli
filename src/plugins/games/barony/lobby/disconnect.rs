use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::{Session, Slot};
use crate::plugins::games::barony::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(DISC)]
#[opcode(Text(Opcode::DISC.into()))]
#[bw(big)]
struct Outgoing {
    // Departing player slot. A peer can leave without closing the host lobby.
    player: u8,
}

pub(super) fn request(player: u8) -> anyhow::Result<Packet> {
    Outgoing { player }.pack()
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // DISC for a peer updates the roster. Only slot zero ends the session.
        if frame::unpack(packet, Slot::unpack)?.is_some_and(|p| p.player == 0)
            && let Some(session) = context.write().await.get_mut::<Session>()
        {
            session.close("Barony host disconnected".into());
        }
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Slot::unpack)?;
    Ok(())
}
