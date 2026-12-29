use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::{Transfer, Transfers};
use crate::client::SharedContext;
use crate::client::prelude::*;

// Local memory budgets, not protocol limits. A server may interleave streams.
const MAX_PENDING: usize = 32 * 1024 * 1024;

// Packets.StreamBegin.total is the compressed transfer length in bytes.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Begin {
    // Key used to associate later StreamChunk records with this transfer.
    stream_id: i32,
    // Expected bytes across all chunks, before inflating a WorldStream.
    total: u32,
    // Packet registry ID of the completed stream. It selects the parser after reassembly.
    kind: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let begin = Begin::unpack(packet)?;
        let mut ctx = context.write().await;
        let transfers = &mut ctx
            .get_mut::<Transfers>()
            .context("Missing stream state")?
            .0;
        let total = begin.total as usize;
        let pending: usize = transfers.values().map(|stream| stream.total).sum();
        ensure!(
            (1..=MAX_PENDING - pending).contains(&total) && transfers.len() < 32,
            "Mindustry stream budget exceeded"
        );
        ensure!(
            !transfers.contains_key(&begin.stream_id),
            "Duplicate Mindustry stream"
        );
        transfers.insert(
            begin.stream_id,
            Transfer {
                total,
                kind: begin.kind,
                bytes: Vec::new(),
            },
        );
        Ok(vec![])
    }
}
