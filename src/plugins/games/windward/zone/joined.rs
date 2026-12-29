use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar,
    connection::{Live, Phase, reject},
    fields::Text,
    objects,
};

use super::types::MAP;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // TcpPlayer.FinishJoiningChannel sends success AFTER the roster,
    // level, objects, destroyed IDs and saved remote calls.
    #[br(assert(success <= 1))]
    success: u8,
    #[br(if(success == 0))]
    reason: Option<Text>,
}

pub(super) struct Handler;

pub(super) fn finish(ctx: &mut CtxMap) -> anyhow::Result<Vec<HandlerOutput>> {
    if let Some(live) = ctx.get_mut::<Live>() {
        live.phase = Phase::Ready;
    }
    let mut out = avatar::advance(ctx)?;
    out.push(HandlerOutput::Requests(vec![Request::Ready]));
    Ok(out)
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let joined = Incoming::unpack(packet)?;
        if let Some(reason) = joined.reason {
            return Ok(reject(&reason.0));
        }
        objects::record(packet, context.clone(), |world, row| {
            world.current_zone(row);
        })
        .await?;
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        match live.phase {
            Phase::Map if live.config.zone != Some(MAP) => {
                live.phase = Phase::Zones;
                Ok(vec![HandlerOutput::Packets(vec![super::request_list()?])])
            }
            Phase::Map | Phase::Entering => finish(&mut ctx),
            _ => Ok(vec![]),
        }
    }
}
