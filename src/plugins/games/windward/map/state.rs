use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar, calls,
    data::{Data, child},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameZone and GameUnit save the full DataNode with the same RFC.
    // The global manager also uses OnSetData for an opaque byte array.
    state: Data,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 1)?;
        objects::record(packet, context.clone(), |world, row| {
            // GameZone is scene object 2 in 3. Procedural, also the target
            // of SetReady and SetCL in the Steam server's saved channels.
            if calls::uid(row) == 2 && world.channel != Some(super::super::zone::MAP) {
                for (key, field) in [("noRespawn", "no_respawn"), ("lockTeams", "lock_teams")] {
                    row[field] = child(&args.state.value, key)
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                        .into();
                }
                world.current_zone(row)
            } else {
                calls::target(world, row)
            }
        })
        .await?;
        avatar::advance(&mut *context.write().await)
    }
}
