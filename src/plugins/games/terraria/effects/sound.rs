use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // NetSoundInfo.WriteSelfTo sends a pixel position and SoundID index.
    // Unset flags leave the style, volume and pitch at the sound's defaults.
    x: f32,
    y: f32,
    sound: u16,
    flags: u8,
    #[br(if(flags & 1 != 0))]
    style: Option<i32>,
    #[br(if(flags & 2 != 0))]
    volume: Option<f32>,
    #[br(if(flags & 4 != 0))]
    pitch: Option<f32>,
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
