use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// AdminRequestCallPacket.write follows the action byte with a tagged TypeIO parameter.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Target player (other in NetServer.adminRequest). The connection supplies the requesting
    // player.
    player_id: i32,
    // Packets.AdminAction ordinal in v160.9. Values 0..4 select kick, ban, trace, wave and
    // switchTeam. The argument type depends on this choice.
    action: u8,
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
        decode::describe(packet, context, Some("params")).await
    }
}
