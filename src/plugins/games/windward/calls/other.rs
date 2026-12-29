use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{data::Data, objects};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(import(count:usize))]
struct Arguments {
    #[br(count=count)]
    arguments: Vec<Data>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // Mods can add named functions and custom serializers. Keep the
        // original header and bytes if a value has no supported layout.
        let mut row: serde_json::Value = serde_json::from_str(&packet.content.json)?;
        let count = row["argument_count"].as_u64().unwrap_or(u64::MAX);
        let end = &packet.metadata.offsets_info["argument_count"];
        let offset = end.offset + end.size;
        if count <= 256 {
            let mut cursor = std::io::Cursor::new(&packet.content.body[offset..]);
            if let Ok(args) = Arguments::read_le_args(&mut cursor, (count as usize,))
                && offset + cursor.position() as usize == packet.content.body.len()
            {
                let mut ctx = MetadataContext {
                    offset,
                    ..Default::default()
                };
                args.calculate(&mut ctx);
                packet.metadata.offsets_info.extend(ctx.metadata);
                row["arguments"] = serde_json::to_value(args.arguments)?;
            }
        }
        packet.set_json(serialize_packet_json(&row)?);
        objects::record(packet, context, |world, row| {
            if row["call_id"].is_number() {
                super::spawn(world, row, "Prefab");
            } else {
                super::target(world, row);
            }
        })
        .await
    }
}
