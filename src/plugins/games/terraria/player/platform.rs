use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MessageBuffer case 164 carries a platform account, not the character
    // name. Nintendo (PlatformUser.Platform = 5) adds a display name.
    player_slot: u8,
    platform: u8,
    account: Text,
    #[br(if(platform == 5))]
    platform_name: Option<Text>,
    host: u8,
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
            world.reference(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
