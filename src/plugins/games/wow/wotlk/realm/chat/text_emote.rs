use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::chat::types::TextEmote;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    guid: u64,
    text_emote: TextEmote,
    // WotLK sends a text variant number, separate from the animation in SMSG_EMOTE.
    emote_number: u32,
    // CMaNGOS counts the UTF-8 terminator, including an empty target name.
    target_name_len: u32,
    #[br(if(target_name_len > 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    target_name: Option<NullTerminated<String>>,
}

pub struct Handler;
#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let _ = Incoming::unpack(packet)?;
        Ok(vec![])
    }
}
