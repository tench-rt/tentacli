use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::FixedString;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::select;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Incoming {
    flags: u8,
    server_count: u16,
    #[br(count = server_count)]
    servers: Vec<Server>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Server {
    index: u16,
    name: FixedString<32>,
    load: u8,
    timezone: i8,
    #[br(little)]
    #[serde(serialize_with = "crate::plugins::games::uo::fields::ipv4")]
    address: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SELECT_SERVER)]
#[opcode(U8(Opcode::SELECT_SERVER))]
#[bw(big)]
struct Outgoing {
    index: u16,
}

pub struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let servers = Incoming::unpack(packet)?.servers;
        let choices = servers
            .into_iter()
            .map(|s| (s.name.text().into_owned(), s.index))
            .collect();
        let ctx = context.read().await;
        let config = Config::get(&ctx)?;

        select(
            super::PLUGIN_LABEL,
            "shard",
            &config.autoselect.shard_name,
            choices,
            |index| Ok(vec![packets(vec![Outgoing { index }.pack()?])]),
        )
    }
}
