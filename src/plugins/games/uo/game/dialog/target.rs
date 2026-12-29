use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        layout!(
            f,
            // Server request 0 permits objects, 1 also permits a ground location (ServUO
            // TargetReq).
            kind: u8,
            // Opaque request ID echoed in the response so consecutive targeting prompts can
            // be distinguished.
            cursor: u32,
            // Cursor intent. 0 neutral, 1 harmful, 2 beneficial, 3 cancel (CancelTarget).
            flags: u8,
            // The reply can supply a selected object or just X/Y and signed Z for a location.
            // The graphic identifies the selected art.
            serial: u32,
            x: u16,
            y: u16,
            reserved: u8,
            z: i8,
            graphic: u16
        );
        Ok(())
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
