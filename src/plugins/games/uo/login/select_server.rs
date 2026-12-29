use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::FixedString;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::select;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Incoming {
    // ServUO AccountLoginAck writes 0x5D here. The individual bits have no verified meaning
    // in this decoder.
    flags: u8,
    // Number of shard records, each 40 bytes including the name padding.
    server_count: u16,
    #[br(count = server_count)]
    servers: Vec<Server>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Server {
    // Shard selection token. The client must echo this value even if the UI reorders the
    // list.
    index: u16,
    // Padded 32-byte shard name, consumed in full before the load byte.
    name: FixedString<32>,
    // Shard fullness percentage reported by the login service.
    load: u8,
    // Signed hour offset from UTC (ServUO ServerInfo.TimeZone).
    timezone: i8,
    // IPv4 in little-endian word order. The subsequent relay packet uses network order.
    #[br(little)]
    #[serde(serialize_with = "crate::plugins::games::uo::fields::ipv4")]
    address: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SELECT_SERVER)]
#[opcode(U8(Opcode::SELECT_SERVER))]
#[bw(big)]
struct Outgoing {
    // Token from the chosen Server record. This request carries no address.
    index: u16,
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
