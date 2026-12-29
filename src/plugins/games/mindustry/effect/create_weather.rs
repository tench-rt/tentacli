use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// CreateWeatherCallPacket transmits wind as two components after the duration.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Weather content ID, separate from the active weather entity ID.
    weather: u16,
    // Strength passed to Weather.create.
    intensity: f32,
    // Lifetime in simulation ticks, nominally 60 per second.
    duration: f32,
    // X/Y components of the wind vector in map space, passed to WeatherState.windVector.
    wind_x: f32,
    wind_y: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}
