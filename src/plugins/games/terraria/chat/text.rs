use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::NetworkText;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // NetTextModule.DeserializeAsClient uses author 255 for server text.
    // Unlike client commands, the server sends recursive NetworkText and RGB.
    author: u8,
    message: NetworkText,
    color: [u8; 3],
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            row["text"] = incoming.message.display().into();
            if incoming.author != 255 {
                world.reference(Key::Player(incoming.author), row);
            }
        })
        .await
    }
}
