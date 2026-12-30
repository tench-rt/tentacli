use super::super::{
    decode::{Decoder, decode},
    events::Tracker,
    social,
};
use crate::client::{SharedContext, prelude::*};

pub(in super::super) fn read(d: &mut Decoder<'_>, own: Option<u8>) -> anyhow::Result<()> {
    let slot = d.u8("slot")?;
    d.flag("spawned")?;
    if d.flag("dead")? {
        d.i32("respawn_ms")?;
    }
    d.flag("pvp")?;
    d.i32("team")?;
    d.flag("same_level")?;
    // ServerClient.setupSyncUpdate omits the container flag entirely for
    // other players. The optional teammate coordinates are whole pixels.
    if own == Some(slot) && d.flag("container_open")? {
        d.i32("container_seed")?;
    }
    if d.flag("team_position")? {
        d.group("position", |d| {
            d.i32("x")?;
            d.i32("y")?;
            Ok(())
        })?;
        d.u8("direction")?;
    }
    social::types::relationship(d)
}

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let slot = Tracker::slot(&*ctx.read().await);
        decode(packet, |d| read(d, slot))?;
        Ok(Vec::new())
    }
}
