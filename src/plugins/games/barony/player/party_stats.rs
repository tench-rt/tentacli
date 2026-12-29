use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::LOBBY_SLOTS;

// STAT has a record for each slot, including disconnected players.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Array index is the party slot. A missing player leaves its position in the array.
    players: [Vitals; LOBBY_SLOTS],
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Vitals {
    // Current and maximum hit points. Current values are signed so a lethal hit can cross
    // zero.
    hp: i16,
    max_hp: u16,
    // Current and maximum magic points in the same slot.
    mp: i16,
    max_mp: u16,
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
