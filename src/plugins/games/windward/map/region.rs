use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::Cell;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar,
    calls::{self, Int},
    fields::Text,
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // ZoneCreator.SetZD sends a single tagged ZoneData, followed by a
    // separately tagged GameZone.RegionType. An instance can use a map
    // cell whose ID differs from the TNet channel the player joined.
    #[br(assert(object_type==253))]
    object_type: u8,
    #[br(assert(class.0=="ZoneData"))]
    class: Text,
    cell: Cell,
    region_type: Int,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 2)?;
        objects::record(packet, context.clone(), |world, row| {
            let cell = args.cell;
            let grid = (cell.grid_x.0, cell.grid_y.0);
            world.grid.insert(cell.id.0, grid);
            if let Some(channel) = world.channel {
                world.grid.insert(channel, grid);
            }
            row["initial_level"] = match cell.distance[0] {
                255 => 13,
                level => level,
            }
            .into();
            world.current_zone(row);
        })
        .await?;
        avatar::advance(&mut *context.write().await)
    }
}
