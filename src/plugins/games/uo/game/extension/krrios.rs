use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::masks;
use crate::plugins::games::uo::protocol::{Fields, layout};

fn krrios(f: &mut Fields, outgoing: bool) -> Result<()> {
    // Direction changes the meaning of 1. It is a guild query from the client and a party
    // location report from the server.
    let action = f.u8("action")?;
    f.label(
        "action",
        match (action, outgoing) {
            (0, true) => "QUERY_PARTY",
            (1, true) => "QUERY_GUILD",
            (1, false) => "PARTY_LOCATIONS",
            (2, false) => "GUILD_MEMBERS",
            (0xFE, false) => "ASSISTANT_FEATURES",
            (0xFF, true) => "RAZOR_ACK",
            _ => "UNKNOWN",
        },
    );
    match (action, outgoing) {
        (0 | 0xFF, true) => {}
        (1, true) => layout!(f, locations: boolean),
        // Set bits in this eight-byte mask disallow assistant features.
        (0xFE, false) => layout!(f, disallowed_features: mask(8, masks::ASSISTANT)),
        (1 | 2, false) => {
            // Party reports always supply positions. Guild reports first announce whether
            // every record includes X, Y and facet.
            let locations = action == 1 || f.boolean("locations")? != 0;
            // A zero serial terminates the list. Guild entries with coordinates also include
            // a hit-point byte after the facet.
            f.until_zero("members", 4, |f| {
                f.u32("serial")?;
                if locations {
                    layout!(f, x: u16, y: u16, map: u8);
                    if action == 2 {
                        f.u8("hits")?;
                    }
                }
                Ok(())
            })?;
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        krrios(f, outgoing)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
