use super::super::{decode::decode, events::Tracker};
use crate::client::{SharedContext, prelude::*};

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let state = ctx.read().await;
        decode(packet, |d| {
            let uid = d.i32("mob_uid")?;
            // Direct movement snaps the client to the new position. The
            // optional suffix uses the class of this UID's SpawnMob.
            d.flag("direct")?;
            let movement = super::types::movement(d)?;
            if (-1..=11).contains(&movement)
                && let Some(kind) = Tracker::species(&state, uid)
            {
                d.extension(|d| super::species::motion(d, kind).map(|_| ()));
            }
            Ok(())
        })?;
        Ok(Vec::new())
    }
}
