use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Float, Int, Vector3},
    objects::{self, Key},
    opcodes::Opcode,
};

use super::types::Point;

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GamePlayer.ChooseRespawn targets the player's avatar. Town -1
    // denotes an open-water location. Reset asks the client to replace
    // its saved respawn point. Tentacli keeps no character save file.
    town_id: Int,
    position: Vector3,
    yaw: Float,
    reset: Flag,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 4)?;
        let mut grant = None;
        objects::record(packet, context.clone(), |world, row| {
            calls::position(row);
            calls::target(world, row);
            if let Ok(town) = u32::try_from(args.town_id.0) {
                world.participant(Key::Entity(town), row);
            }
            if let Some(sender) = row["sender_id"].as_i64() {
                grant = Some((sender as i32, calls::uid(row)));
            }
        })
        .await?;
        // Only a live directed message carries WWServer's sender prefix.
        // Old saved messages remain inspectable without creating anything.
        if matches!(
            packet.metadata.opcode,
            PacketOpcode::U8(Opcode::FORWARD_TO_PLAYER)
        ) && let Some((sender, uid)) = grant
        {
            let point = Point {
                position: args.position.0,
                yaw: args.yaw.0,
            };
            return super::spawn::granted(&mut *context.write().await, sender, uid, point);
        }
        Ok(vec![])
    }
}
