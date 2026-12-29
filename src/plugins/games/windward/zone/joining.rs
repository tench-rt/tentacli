use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    connection::{Live, Phase},
    objects,
    player::Profile,
};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    channel_id: i32,
    // TcpPlayer.FinishJoiningChannel excludes the joining player. Each
    // variable-sized profile ends exactly where the next Int32 ID starts.
    #[br(assert(count >= 0))]
    count: i16,
    #[br(count=count)]
    players: Vec<Profile>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let roster = Incoming::unpack(packet)?;
        // A server-initiated transfer can start while already playing.
        // Wait for the new channel's final join before acting on its host.
        if let Some(live) = context.write().await.get_mut::<Live>()
            && live.phase == Phase::Ready
        {
            live.phase = Phase::Entering;
        }
        objects::record(packet, context, |world, row| {
            world.enter(roster.channel_id);
            world.current_zone(row);
            if let Some(players) = row["players"].as_array_mut() {
                for (entry, player) in players.iter_mut().zip(&roster.players) {
                    player.observe(world, entry);
                }
            }
        })
        .await
    }
}
