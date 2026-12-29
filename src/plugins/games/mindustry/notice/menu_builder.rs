use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::fields::Text;

// UI descriptions remain passive data. The custom widget tree follows
// the fixed fields and is never executed by the observer.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Client dialog key for updates and close requests.
    menu: i32,
    // Opaque 64-bit value echoed in MenuResult so the server can correlate the response.
    token: i64,
    // Optional heading of the generated dialog.
    title: Text,
    // Close the dialog when the player presses a button.
    hide_on_click: u8,
    // Dismiss the previous dialog with this ID when replacing it.
    hide_previous: u8,
    // Make the dialog fill its parent instead of sizing it to the content.
    fill_screen: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}
