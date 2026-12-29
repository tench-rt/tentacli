use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use serde_json::json;

use super::super::channel::{Live, Phase};
use super::super::opcodes::Connectionless as Opcode;
use super::{SteamSession, types};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::cs16::config::Connection;

pub struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: SharedContext) -> Result<Vec<HandlerOutput>> {
        // SVC_GetChallenge adds the server Steam ID and secure flag
        // only for "getchallenge steam".
        let playing = context
            .read()
            .await
            .get::<Live>()
            .is_some_and(|l| l.config.team.is_player());
        let mut packet = types::outgoing(Opcode::GETCHALLENGE, if playing { "steam" } else { "" });
        let meaning = if playing {
            "Request a Steam player connection"
        } else {
            "Request an HLTV connection challenge"
        };
        packet.set_json(json!({"opcode_meaning":meaning}).to_string());
        Ok(vec![HandlerOutput::Packets(vec![packet])])
    }
}

pub(super) struct Handler;

fn connect_packet(config: &Connection, challenge: i32, auth: Option<(u64, &[u8])>) -> Packet {
    let (protocol, ticket, role) = match auth {
        // SV_CheckKeyInfo reads a legacy 32-character client identifier.
        // The Steam ticket after the newline authenticates the account.
        Some((account, ticket)) => (
            format!(r"\prot\3\unique\-1\raw\steam\cdkey\{account:032x}"),
            ticket,
            "Player",
        ),
        // Server::SendConnectPacket uses protocol 2 for HLTV proxies
        // even on servers advertising Steam authentication to players.
        None => (
            format!(r"\prot\2\unique\-1\raw\{:032x}", rand::random::<u128>()),
            &[][..],
            "HLTV proxy",
        ),
    };
    let mut userinfo = format!(r"\name\{}", config.name);
    if auth.is_none() {
        userinfo
            .push_str(r"\*hltv\1\cl_lw\1\cl_lc\1\rate\20000\cl_updaterate\20\hspecs\0\hslots\0");
    } else {
        userinfo.push_str(r"\cl_lw\1\cl_lc\1\rate\25000\cl_updaterate\20\_vgui_menus\1");
    }
    if !config.password.is_empty() {
        userinfo.push_str(r"\password\");
        userinfo.push_str(&config.password);
    }
    let args = format!(r#"48 {challenge} "{protocol}" "{userinfo}""#);
    let mut connect = types::with_ticket(Opcode::CONNECT, &args, ticket);
    connect.set_body(format!("48 {challenge}").into_bytes());
    connect.set_json(json!({"protocol":48, "challenge":challenge, "role":role}).to_string());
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
    connect
}

async fn player_auth(
    session: Option<SteamSession>,
    config: &Connection,
    protocol: &str,
    mut tokens: std::str::SplitAsciiWhitespace<'_>,
) -> Result<(SteamSession, u64, Vec<u8>)> {
    ensure!(
        protocol == "3",
        "The server did not offer Steam player authentication"
    );
    let id = tokens
        .next()
        .context("Missing server Steam ID")?
        .parse::<u64>()?;
    let secure = match tokens.next() {
        Some("0") => false,
        Some("1") => true,
        _ => anyhow::bail!("Invalid Steam secure flag"),
    };
    let endpoint = config.host.parse()?;
    let session = session.context("Missing Steam player session")?;
    tokio::task::spawn_blocking(move || session.connect(endpoint, id, secure)).await?
}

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
        let Some(protocol) = tokens.next() else {
            return Ok(vec![]);
        };
        let (config, session) = {
            let mut ctx = context.write().await;
            let live = ctx.get_mut::<Live>().context("No GoldSrc connection")?;
            if live.phase != Phase::Challenge {
                return Ok(vec![]);
            }
            (live.config.clone(), live.steam.take())
        };
        let (connect, steam) = if config.team.is_player() {
            match player_auth(session, &config, protocol, tokens).await {
                Ok((session, account, ticket)) => (
                    connect_packet(&config, challenge, Some((account, &ticket))),
                    Some(session),
                ),
                Err(error) => {
                    return Ok(vec![
                        HandlerOutput::Messages(vec![Message {
                            msg_type: MsgType::Error,
                            text: format!("CS 1.6 player authentication: {error:#}"),
                        }]),
                        HandlerOutput::Requests(vec![Request::Disconnect(1)]),
                    ]);
                }
            }
        } else {
            (connect_packet(&config, challenge, None), None)
        };
        let mut ctx = context.write().await;
        let Some(live) = ctx
            .get_mut::<Live>()
            .filter(|live| live.phase == Phase::Challenge)
        else {
            return Ok(vec![]);
        };
        live.steam = steam;
        live.phase = Phase::Connecting;
        Ok(vec![HandlerOutput::Packets(vec![connect])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::cs16::{Cs16Plugin, config::Team};

    #[test]
    fn cs16_player_connect_keeps_credentials_out_of_packets_and_ten() -> Result<()> {
        let config = Connection {
            name: "Local player".into(),
            host: "127.0.0.1:27015".into(),
            password: "private_password".into(),
            team: Team::Ct,
        };
        // Fixture bytes include terminators that must survive binary framing.
        let blob = b"\0binary\nfixture\xff";
        let mut packet = connect_packet(&config, -7, Some((123, blob)));
        let send = packet.take_for_send();
        let (header, bytes) = send.outgoing_body()?[4..].split_at(
            send.outgoing_body()?[4..]
                .iter()
                .position(|&b| b == b'\n')
                .unwrap()
                + 1,
        );
        let line = std::str::from_utf8(header)?;
        assert!(line.starts_with("connect 48 -7 "));
        assert!(line.contains(r"\prot\3\"));
        assert!(!line.contains("*hltv"));
        assert!(line.contains(&config.password));
        assert_eq!(bytes, blob);
        assert_eq!(packet.content.body, b"48 -7");
        assert!(packet.content.encoded_body.is_none());
        assert!(!packet.content.json.contains("private_password"));
        let profile = Cs16Plugin::default().session_profile().unwrap();
        assert!(!(profile.allowed)(&packet));
        Ok(())
    }
}
