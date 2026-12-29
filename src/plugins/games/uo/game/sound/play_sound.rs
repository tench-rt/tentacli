use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // 0 repeats the effect quietly, 1 plays once (the ServUO.PlaySound default).
    playback_mode: u8,
    // Index into the client's sound assets. This number is independent of the music track
    // table.
    sound: u16,
    // ServUO writes zero even for an audible effect. The client also uses distance.
    volume: u16,
    // Position of the sound source in map tiles. A mobile serial is unnecessary.
    x: u16,
    y: u16,
    // Signed elevation of the sound source, widened to 16 bits.
    z: i16,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        Incoming::unpack(packet).map(drop)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
