use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use flate2::bufread::ZlibDecoder;
use serde::Serialize;
use std::io::Read;

use super::types::Transfers;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

// Local budget for the decompressed WorldStream.
const MAX_WORLD: usize = 128 * 1024 * 1024;

// A 32-bit stream ID and 16-bit byte count precede each chunk in Packets.StreamChunk.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Chunk {
    // Select the in-progress StreamBegin. Chunks for different streams may alternate.
    stream_id: i32,
    // Number of payload bytes in this chunk only. Completion depends on the running total.
    length: u16,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_ASSETS)]
#[opcode(U8(Opcode::REQUEST_ASSETS))]
#[bw(big)]
struct RequestAssets {
    // Number of asset IDs in the request. Sending zero declares no missing assets.
    count: u16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let chunk = Chunk::unpack(packet)?;
        let payload = &packet.content.body[6..];
        ensure!(
            payload.len() == usize::from(chunk.length),
            "Invalid stream chunk length"
        );
        let transfer = {
            let mut ctx = context.write().await;
            let transfers = &mut ctx
                .get_mut::<Transfers>()
                .context("Missing stream state")?
                .0;
            let stream = transfers
                .get_mut(&chunk.stream_id)
                .context("Unknown Mindustry stream")?;
            ensure!(
                payload.len() <= stream.total - stream.bytes.len(),
                "Oversized stream chunk"
            );
            stream.bytes.extend_from_slice(payload);
            if stream.bytes.len() < stream.total {
                return Ok(vec![]);
            }
            transfers
                .remove(&chunk.stream_id)
                .context("Missing completed stream")?
        };
        match transfer.kind {
            Opcode::WORLD_STREAM => {
                // NetClient inflates the complete WorldStream. The capture has
                // already saved this chunk, so replay reconstructs the same body.
                let mut world = Vec::new();
                ZlibDecoder::new(transfer.bytes.as_slice())
                    .take(MAX_WORLD as u64 + 1)
                    .read_to_end(&mut world)?;
                ensure!(
                    world.len() <= MAX_WORLD,
                    "Mindustry world exceeds local limit"
                );
                *packet = Packet::default();
                packet.set_opcode(Opcode::WORLD_STREAM.into());
                packet.set_packet_name("WORLD_STREAM".into());
                packet.set_packet_size(transfer.total);
                packet.metadata.decompressed = true;
                packet.set_body(world);
            }
            // No renderer: tell NetServer.requestAssets that nothing is needed.
            Opcode::ASSET_REQUIREMENT_STREAM => {
                return Ok(vec![HandlerOutput::Packets(vec![
                    RequestAssets { count: 0 }.pack()?,
                ])]);
            }
            _ => {}
        }
        Ok(vec![])
    }
}
