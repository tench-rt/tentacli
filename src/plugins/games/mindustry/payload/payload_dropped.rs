use anyhow::Context;
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::tracking;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;
use crate::plugins::games::mindustry::world::World;

// PayloadDroppedCallPacket writes the carrier with TypeIO.writeUnit before the world position.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Carrier releasing its payload. The payload is taken from its existing cargo state.
    unit: Reference,
    // InputHandler.requestDropPayload clamps this point to four tiles from the carrier.
    // The host sends the attempt before PayloadComp.dropLastPayload tests placement.
    x: f32,
    y: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let drop = Incoming::unpack(packet)?;
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut data = decode::fields(packet, world, None)?;
        let mut updates = vec![];
        let carrier = u64::from(drop.unit.id);
        if drop.unit.tag == 2
            && let Some(placement) = tracking::predict(world, carrier, drop.x, drop.y)
        {
            let row = &placement.row;
            // Keep the command's original floating-point coordinates and offsets.
            // The building ID and its contents refer to the inferred destination.
            data["building_id"] = row["object_id"].clone();
            data["building_kind"] = "Building".into();
            data["building_name"] = row["name"].clone();
            data["tile"] = row["tile"].clone();
            data["placement_pending"] = true.into();
            for key in [
                "item_stack_ids",
                "item_stack_kind",
                "liquid_stack_ids",
                "liquid_stack_kind",
            ] {
                if let Some(value) = row.get(key) {
                    data[key] = value.clone();
                }
            }
            updates.push(tracking::place(carrier, placement));
        }
        packet.set_json(serialize_packet_json(&data)?);
        Ok(updates)
    }
}
