use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // PC 1.4.6 sends this advertisement before the slot assignment. The
    // advertised host and UPnP endpoint are never used as redirect targets.
    port: i32,
    world: Text,
    machine: Text,
    width_tiles: u16,
    crimson: u8,
    game_mode: i32,
    max_players: u8,
    players: u8,
    description: Text,
    mapped: u8,
    #[br(if(mapped != 0))]
    external_ip: Option<Text>,
    #[br(if(mapped != 0))]
    external_port: Option<i32>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        Ok(vec![])
    }
}
