use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// TileConfigCallPacket.write prepends the issuing player on the server relay. The tagged configuration follows the tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Player responsible for the change. TypeIO.writeEntity can also encode a missing player
    // as -1.
    player_id: i32,
    // Building whose block type determines how to interpret the following TypeIO object.
    tile: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let t = Incoming::unpack(packet)?;
        super::changes::change(packet, context, t.tile, None, false).await
    }
}
