use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// SKIL stores the level and the notification bit in one byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    player: u8,
    // Index of the ability being updated in the player proficiency table.
    proficiency: u8,
    // Bits 0..6 carry the new level. The serializer masks out the notification bit.
    #[serde(serialize_with = "level")]
    proficiency_value: u8,
    // Bit 7 requests feedback to the player. This computed field consumes no extra byte.
    #[br(calc = Notify(proficiency_value & 0x80 != 0))]
    notify: Notify,
}

fn level<S: serde::Serializer>(value: &u8, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u8(value & 0x7f)
}

#[derive(Serialize)]
struct Notify(bool);

impl CalculateMetadata for Notify {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                offset: ctx.offset - 1,
                size: 1,
            },
        );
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
