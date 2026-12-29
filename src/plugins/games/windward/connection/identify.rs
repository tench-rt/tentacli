use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::types::{Live, Phase, reject};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{fields::Text, opcodes::Opcode};

// TcpProtocol.VerifyRequestID checks the network version. GameConfig.version
// is a separate value carried by the player's root DataNode.
const PROTOCOL: i32 = 12;
const GAME_VERSION: i32 = 1706170;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_ID)]
#[opcode(U8(Opcode::REQUEST_ID))]
#[bw(little)]
struct Hello {
    protocol: i32,
    name: Text,
    player: Observer,
}

// MyPlayer.isObserver and UIGameChat's /obs read the boolean child of
// the Version node. Send it at login so even the first roster sees it.
// This profile has no character inventory, Steam account or device ID.
#[derive(BinWrite, Serialize, FieldsMetadata)]
struct Observer {
    root_type: u8,
    root_name: Text,
    value_type: u8,
    version: i32,
    children: u8,
    key: Text,
    flag_type: u8,
    observer: u8,
    leaf_children: u8,
}

pub(crate) struct Identify;

#[async_trait]
impl OutputBuilder for Identify {
    async fn build(&mut self, context: SharedContext) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = context.read().await;
        let Some(live) = ctx.get::<Live>() else {
            return Ok(vec![]);
        };
        let hello = Hello {
            protocol: PROTOCOL,
            name: Text(live.config.name.clone()),
            player: Observer {
                root_type: 14, // DataNode
                root_name: Text("Version".into()),
                value_type: 4, // Int32
                version: GAME_VERSION,
                children: 1,
                key: Text("observer".into()),
                flag_type: 1, // Boolean
                observer: 1,
                leaf_children: 0,
            },
        };
        Ok(vec![HandlerOutput::Packets(vec![hello.pack()?])])
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A refused verification has protocol 0 and no player/time suffix.
    protocol: i32,
    #[br(if(protocol == PROTOCOL))]
    player_id: Option<i32>,
    // DateTime.UtcNow.Ticks / 10000 (milliseconds since 0001-01-01 UTC).
    #[br(if(protocol == PROTOCOL))]
    server_ms: Option<i64>,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_SET_ALIAS)]
#[opcode(U8(Opcode::REQUEST_SET_ALIAS))]
#[bw(little)]
struct Alias {
    // GameServer.ProcessPlayerPacket requires an alias before joining.
    // The standalone observer only advertises its configured public name.
    alias: Text,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_PING)]
#[opcode(U8(Opcode::REQUEST_PING))]
#[bw(little)]
struct Ping;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let response = Incoming::unpack(packet)?;
        let Some(id) = response.player_id.filter(|id| *id > 0) else {
            return Ok(reject("server rejected TNet protocol 12"));
        };
        let mut ctx = context.write().await;
        ctx.entry::<super::super::objects::World>()
            .or_default()
            .local = Some(id);
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        if live.phase != Phase::Hello {
            return Ok(vec![]);
        }
        live.phase = Phase::Directory;
        let alias = Alias {
            alias: Text(live.config.name.clone()),
        }
        .pack()?;
        let cancel = live.cancel.clone();
        let packets = live.packets.clone();
        let ping = Ping.pack()?;
        // TcpProtocol.timeoutTime defaults to 20 s. Keep the connection alive
        // while a user is deciding which channel to observe.
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {
                        if packets.send(vec![ping.clone()]).await.is_err() { break; }
                    }
                }
            }
        });
        Ok(vec![HandlerOutput::Packets(vec![
            alias,
            super::super::zone::request_list()?,
        ])])
    }
}
