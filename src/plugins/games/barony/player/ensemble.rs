use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::List;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Music updates are packed back to back in four-byte words until the end of ENSM.
    #[br(parse_with = binrw::helpers::until_eof, map = |entries: Vec<EnsembleUpdate>| List(entries))]
    #[serde(skip_serializing_if = "List::is_empty")]
    ensemble_updates: List<EnsembleUpdate>,
}

// The low seven bits are a one-based player slot. No extra bytes follow it.
#[derive(BinRead, Serialize)]
struct EnsembleUpdate {
    // Full ensembleDataUpdate word retained by the client for its music state.
    encoded: u32,
    // Derived zero-based index. An encoded slot of zero produces -1 and is ignored by the
    // game.
    #[br(calc = (encoded & 0x7f) as i32 - 1)]
    player: i32,
}

impl CalculateMetadata for EnsembleUpdate {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let start = ctx.offset;
        for key in ["encoded", "player"] {
            ctx.metadata.insert(
                format!("{}/{key}", ctx.current_key),
                MetadataValue {
                    offset: start,
                    size: 4,
                },
            );
        }
        ctx.offset += 4;
        ctx
    }
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}
