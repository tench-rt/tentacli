use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

fn trade(f: &mut Fields) -> Result<()> {
    // 0 opens a trade, 1 cancels it, 2 updates acceptance, 3 updates offered funds and 4
    // reports the ledger.
    let action = f.u8("action")?;
    f.u32("serial")?;
    match action {
        0 => {
            // These two container serials identify the separate item offers. The optional
            // name belongs to the other trader.
            layout!(f, local_container: u32, remote_container: u32);
            if f.boolean("has_name")? != 0 {
                f.remainder_text("name", Text::Utf8)?;
            }
        }
        1 => {}
        2 => {
            // Consent flags each occupy four bytes. A shorter message can omit the remote
            // decision.
            f.bool_field("accepted", 4)?;
            if f.has("remote_accepted") {
                f.bool_field("remote_accepted", 4)?;
            }
            if f.has("reserved") {
                f.u8("reserved")?;
            }
        }
        3 | 4 => {
            // Gold and platinum are independent currency amounts. action determines whether
            // this is an offer or a balance.
            layout!(f, gold: u32, platinum: u32);
            if f.has("reserved") {
                f.u8("reserved")?;
            }
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        trade(f)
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
