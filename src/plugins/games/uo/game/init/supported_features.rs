use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Features {
    // Shard feature mask. Examples in masks::FEATURES include 0x10 for Age of Shadows and
    // 0x10000 for Stygian Abyss.
    #[serde(serialize_with = "crate::plugins::games::uo::inspection::masks::features")]
    flags: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyFeatures {
    // Short form with the same low bits. Expansions above bit 15 cannot be advertised here.
    #[serde(serialize_with = "crate::plugins::games::uo::inspection::masks::features")]
    flags: u16,
}

// Older shards send only the low 16 bits of the feature mask.
pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    if packet.content.body.len() == 2 {
        LegacyFeatures::unpack(packet)?;
    } else {
        Features::unpack(packet)?;
    }
    Ok(())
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
        inspect(packet)?;
        Ok(vec![])
    }
}
