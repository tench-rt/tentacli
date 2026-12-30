use super::super::{
    decode::{Decoder, decode},
    events::Tracker,
};
use crate::client::{SharedContext, prelude::*};

// NetworkFieldRegistry.tickSync sends only changed field indices. Their
// types depend on the class registered for this mob UID on this level.
pub(in super::super) fn read(d: &mut Decoder<'_>, ctx: &CtxMap) -> anyhow::Result<()> {
    let hash = d.i32("level_hash")?;
    let uid = d.i32("mob_uid")?;
    if !Tracker::species_on_level(ctx, uid, hash).is_some_and(super::species::human) {
        return d.blob("fields_bytes");
    }
    d.content("fields", |d| {
        let n = d.u16("count")?;
        anyhow::ensure!(n <= 8, "Too many HumanShop field updates");
        for i in 0..n {
            let index = d.u16(&format!("field_{i}"))?;
            super::species::field(d, index)?;
        }
        Ok(())
    })
}

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = ctx.read().await;
        decode(packet, |d| read(d, &ctx))?;
        Ok(Vec::new())
    }
}
