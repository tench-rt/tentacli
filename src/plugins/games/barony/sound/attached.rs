use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// SNEL identifies an emitter by UID. stationOpenSound and net.cpp use
// a 16-bit volume here, unlike the final one-byte volume in SNDP/SNDG.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sample index in the client sound list.
    sound: u16,
    // World entity that supplies the playback position.
    uid: u32,
    volume: u16,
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
