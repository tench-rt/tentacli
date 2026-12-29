use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, layout};

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // Older 0x31 ends here. From 5.0.0.1 this opcode can carry a PET_WINDOW owner and
            // a counted list of pets (Opcode::packet_name).
            if f.has("owner") {
                f.u32("owner")?;
                let count = f.u8("count")?;
                f.list("pets", count.into(), |f| {
                    // Each pet has its own mobile serial and raw status byte. The flag
                    // meanings are left open for shard-specific variants.
                    layout!(f, serial: u32, flags: mask(1, &[]));
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
