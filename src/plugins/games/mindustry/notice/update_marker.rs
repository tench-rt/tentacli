use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// UpdateMarkerCallPacket writes three doubles whose meaning depends on the control byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Map marker ID assigned when the marker was created.
    marker: i32,
    // Ordinal of LMarkerControl. Interpret the following three numbers together with this
    // operation and the marker kind.
    control: u8,
    // For pos this is X in tiles. For shape it is the polygon side count.
    p1: f64,
    // For pos this is Y in tiles. For shape it enables filling when nonzero.
    p2: f64,
    // Third operand when required. For posi the operands are vertex index, X and Y.
    p3: f64,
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
