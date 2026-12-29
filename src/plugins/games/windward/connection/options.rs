use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar,
    data::{Node, child},
    objects::World,
};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // WWServer sends a bare DataNode on login (66), repeats it at the
    // first channel join (67), then sends individual option nodes (68).
    options: Node,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let options = Incoming::unpack(packet)?.options.value;
        // GameConfig reads playerShips from the login options and later
        // accepts a single named option from the server.
        let allowed = if options["name"] == "playerShips" {
            options["value"].as_bool()
        } else {
            child(&options, "playerShips").and_then(|v| v.as_bool())
        };
        if let Some(allowed) = allowed {
            let mut ctx = context.write().await;
            ctx.entry::<World>().or_default().server_ships = Some(allowed);
            return avatar::advance(&mut ctx);
        }
        Ok(vec![])
    }
}
