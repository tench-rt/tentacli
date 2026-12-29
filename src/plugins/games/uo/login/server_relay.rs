use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::net::Ipv4Addr;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::game;
use crate::plugins::games::uo::login::{self, RelayKey};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Incoming {
    // IPv4 in network order. 0.0.0.0 reuses the login host.
    #[serde(serialize_with = "crate::plugins::games::uo::fields::ipv4")]
    address: u32,
    // Game service TCP port in big-endian order.
    port: u16,
    // Private relay value for the game connection. The inspector omits it from JSON and
    // clears the corresponding bytes.
    #[serde(skip)]
    key: u32,
}

pub(super) fn unpack(packet: &mut Packet) -> anyhow::Result<Incoming> {
    let relay = Incoming::unpack(packet);
    if let Some(key) = packet.content.body.get_mut(6..) {
        key.fill(0);
    }
    relay
}

pub(super) struct Handler {
    pub(super) preview: bool,
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if self.preview {
            return crate::plugins::games::uo::game::preview(packet, context).await;
        }
        let relay = unpack(packet)?;
        let ip = Ipv4Addr::from(relay.address);
        let ctx = context.read().await;
        let config = Config::get(&ctx)?;
        let address = match &config.connection.game_host {
            Some(host) => host.clone(),
            None if ip.is_unspecified() => {
                // 0.0.0.0 means the login host. The game port can still differ.
                let (host, _) = config
                    .connection
                    .host
                    .rsplit_once(':')
                    .ok_or_else(|| anyhow::anyhow!("Missing UO login port"))?;
                format!("{host}:{}", relay.port)
            }
            None => format!("{ip}:{}", relay.port),
        };
        let key = RelayKey(relay.key.to_be_bytes());
        Ok(vec![HandlerOutput::Requests(vec![
            Request::SetContext(Some(Box::new(move |ctx| {
                ctx.insert(key);
            }))),
            Request::Connect(game::PLUGIN_LABEL, address),
            Request::Drop(login::PLUGIN_LABEL),
        ])])
    }
}
