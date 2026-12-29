use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar,
    connection::Live,
    objects::{self, Key, World},
};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The host simulates the channel. WWServer can reassign it when
    // a player leaves, independently of faction ownership.
    player_id: i32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context.clone(), |world, row| {
            world.host = Some(incoming.player_id);
            row["local_host"] = (world.host == world.local).into();
            world.participant(Key::Player(incoming.player_id), row);
            world.current_zone(row);
        })
        .await?;
        let mut ctx = context.write().await;
        let mut out = avatar::advance(&mut ctx)?;
        if ctx.get::<Live>().is_some()
            && ctx.get::<World>().is_some_and(|world| {
                world.local == Some(incoming.player_id) && world.channel != Some(super::types::MAP)
            })
        {
            out.push(HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Info,
                text: "Windward assigned Tentacli as host. The saved zone is visible without world simulation.".into(),
            }]));
        }
        Ok(out)
    }
}
