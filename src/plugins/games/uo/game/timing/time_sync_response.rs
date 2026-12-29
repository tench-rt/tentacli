use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

// Three millisecond timestamps in order. Subtract server receive from server send to isolate
// processing time. The echoed client value pairs this sample with its request.
pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        f.alias("client_time_ms", "client_time");
        f.alias("server_receive_time_ms", "server_receive_time");
        f.alias("server_send_time_ms", "server_send_time");
        layout!(f, client_time_ms: u64, server_receive_time_ms: u64, server_send_time_ms: u64);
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
