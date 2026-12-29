use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::json;

use super::super::channel::{Live, Phase};
use super::super::opcodes::Connectionless as Opcode;
use super::types;
use crate::client::SharedContext;
use crate::client::prelude::*;

pub struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, _: SharedContext) -> Result<Vec<HandlerOutput>> {
        let mut packet = types::outgoing(Opcode::GETCHALLENGE, "");
        packet
            .set_json(json!({"opcode_meaning":"Request an HLTV connection challenge"}).to_string());
        Ok(vec![HandlerOutput::Packets(vec![packet])])
    }
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        // S2C_CHALLENGE starts with A00000000. GoldSrc prints the challenge
        // as an unsigned decimal string, but connect uses the signed int.
        let line = types::text(packet, "challenge_response");
        let mut tokens = line.split_ascii_whitespace();
        let Some(challenge) = tokens.nth(1).and_then(|s| {
            s.parse::<u32>()
                .ok()
                .map(|n| n as i32)
                .or_else(|| s.parse().ok())
        }) else {
            return Ok(vec![]);
        };
        let mut ctx = context.write().await;
        let live = ctx.get_mut::<Live>().context("No HLTV connection")?;
        if live.phase != Phase::Challenge || tokens.next().is_none() {
            return Ok(vec![]);
        }
        let config = &live.config;
        // HLTV Server::SendConnectPacket uses protocol 2 for proxies even
        // when the server also advertises Steam authentication for players.
        // SV_FinishCertificateCheck requires a 32-byte proxy identifier.
        let proxy = format!("{:032x}", rand::random::<u128>());
        let mut userinfo = format!(
            r"\name\{}\*hltv\1\cl_lw\1\cl_lc\1\rate\20000\cl_updaterate\20\hspecs\0\hslots\0",
            config.name
        );
        if !config.password.is_empty() {
            userinfo.push_str(r"\password\");
            userinfo.push_str(&config.password);
        }
        let args = format!(r#"48 {challenge} "\prot\2\unique\-1\raw\{proxy}" "{userinfo}""#);
        let mut connect = types::outgoing(Opcode::CONNECT, &args);
        // Only the serializer receives the private wire copy. Neither the
        // userinfo nor the proxy identity is retained in JSON, hex or TEN.
        connect.set_body(format!("48 {challenge}").into_bytes());
        connect.set_json(
            json!({"protocol":48, "challenge":challenge, "role":"HLTV proxy"}).to_string(),
        );
        connect
            .metadata
            .offsets_info
            .insert("protocol".into(), MetadataValue { offset: 0, size: 2 });
        connect.metadata.offsets_info.insert(
            "challenge".into(),
            MetadataValue {
                offset: 3,
                size: connect.content.body.len() - 3,
            },
        );
        live.phase = Phase::Connecting;
        Ok(vec![HandlerOutput::Packets(vec![connect])])
    }
}
