use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Text};

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CLIENT_VERSION)]
#[opcode(U8(Opcode::CLIENT_VERSION))]
#[bw(big)]
struct ClientVersion {
    // Dotted version returned as a NUL-terminated string. LOGIN_SEED instead uses four
    // separate numeric words.
    #[bw(write_with = crate::client::packet::helpers::null_terminated)]
    version: NullTerminated<String>,
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        // Shards may send an empty version query or append a version string.
        if f.has("version") {
            f.remainder_text("version", Text::Utf8)?;
        }
        Ok(())
    })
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
        let ctx = context.read().await;
        let config = Config::get(&ctx)?;
        inspect(packet)?;
        let [major, minor, build, revision] = config.game.version;
        let reply = ClientVersion {
            version: format!("{major}.{minor}.{build}.{revision}").into(),
        };
        Ok(vec![packets(vec![reply.pack()?])])
    }
}
