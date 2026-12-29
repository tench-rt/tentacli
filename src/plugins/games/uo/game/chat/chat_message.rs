use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, Text};

fn chat(f: &mut Fields) -> Result<()> {
    // The command determines whether the first UTF-16BE string names a channel, a participant
    // or the message itself. Some commands end after this word.
    let command = f.u16("command")?;
    if !f.has("language") {
        return Ok(());
    }
    // Fixed four-byte language tag before the variable command body.
    f.fixed("language", 4)?;
    if !f.has("text") {
        return Ok(());
    }
    match command {
        0x03E8..=0x03E9 | 0x03F1 | 0x03F4 => {
            // The channel name can be followed by a two-byte boolean declaring a password
            // requirement.
            f.terminated("channel", Text::Big)?;
            if f.has("password_required") {
                f.bool_field("password_required", 2)?;
            }
        }
        0x03ED..=0x03EF | 0x25..=0x27 => {
            if matches!(command, 0x03EE | 0x25..=0x27) {
                // Role belongs to the participant named by the following UTF-16 string.
                f.u16("role")?;
            }
            f.terminated("username", Text::Big)?;
        }
        _ => f.terminated("text", Text::Big)?,
    }
    if f.has("message") {
        f.remainder_text("message", Text::Big)?;
    }
    Ok(())
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| chat(f))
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
