use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, StringArg},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameUnit.SetName is also used by GameTown. Keep the existing UID
    // so renaming updates the pinned card and its previous activity.
    unit_name: StringArg,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 1)?;
        objects::record(packet, context, |world, row| {
            let key = world.key(calls::uid(row));
            let kind = world.kind(key).unwrap_or("Unit");
            if let Some(name) = row["unit_name"].as_str().filter(|n| !n.trim().is_empty()) {
                let name = name.to_owned();
                if kind == "Ship" {
                    row["uses_captain_name"] = false.into();
                }
                world.update(key, kind, name, row);
            } else {
                world.reference(key, row);
            }
        })
        .await
    }
}
