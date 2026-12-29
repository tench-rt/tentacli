use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::Cell;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls,
    fields::{Compact, Text},
    objects,
};

// WorldData.Serialize writes a homogeneous ZoneData[] in map order.
#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    #[br(assert(object_type == 253))]
    object_type: u8,
    #[br(assert(class.0 == "WorldData"))]
    class: Text,
    seed: Compact,
    size: Compact,
    #[br(assert(array_type == 100))]
    array_type: u8,
    #[br(assert(element_type == 254))]
    element_type: u8,
    #[br(assert(element_class.0 == "ZoneData[]"))]
    element_class: Text,
    #[br(assert(homogeneous == 1))]
    homogeneous: u8,
    // Local limit for a fully expanded inspector, not a server rule.
    #[br(assert((0..=16384).contains(&count.0)))]
    count: Compact,
    #[br(count=count.0)]
    zones: Vec<Cell>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let map = calls::arguments::<Arguments>(packet, 1)?;
        objects::record(packet, context, |world, row| {
            world.seed = Some(map.seed.0);
            world.grid = map
                .zones
                .into_iter()
                .map(|cell| (cell.id.0, (cell.grid_x.0, cell.grid_y.0)))
                .collect();
            world.current_zone(row);
        })
        .await
    }
}
