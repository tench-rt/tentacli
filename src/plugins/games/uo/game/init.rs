use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::{LoginMessage, message};

use super::{InWorld, select_character};

#[derive(Default)]
pub struct InitProcessor {
    character_list_received: bool,
}

impl Processor for InitProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            // A repeated list must never send another create or play request.
            Opcode::CHARACTER_LIST => {
                let select = !self.character_list_received;
                self.character_list_received = true;
                vec![Box::new(select_character::Handler { select })]
            }
            Opcode::LOGIN_REJECT | Opcode::POPUP_MESSAGE => vec![Box::new(LoginMessage)],
            Opcode::SUPPORTED_FEATURES
            | Opcode::CLIENT_VERSION
            | Opcode::LOGIN_COMPLETE
            | Opcode::LOGOUT_ACK => vec![Box::new(Handler)],
            _ => vec![],
        })
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Features {
    #[serde(serialize_with = "crate::plugins::games::uo::inspection::masks::features")]
    flags: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LegacyFeatures {
    #[serde(serialize_with = "crate::plugins::games::uo::inspection::masks::features")]
    flags: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LoginConfirm {
    serial: u32,
    reserved: u32,
    body: u16,
    x: u16,
    y: u16,
    z: i16,
    direction: u8,
    unknown: u8,
    #[serde(flatten)]
    skip: crate::plugins::games::uo::fields::Skip<4>,
    map_x: u16,
    map_y: u16,
    map_width: u16,
    map_height: u16,
    #[serde(flatten)]
    skip2: crate::plugins::games::uo::fields::Skip<6>,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CLIENT_VERSION)]
#[opcode(U8(Opcode::CLIENT_VERSION))]
#[bw(big)]
struct ClientVersion {
    #[bw(write_with = crate::client::packet::helpers::null_terminated)]
    version: NullTerminated<String>,
}

struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        match u8::try_from(&packet.metadata.opcode)? {
            Opcode::SUPPORTED_FEATURES if packet.content.body.len() == 2 => {
                LegacyFeatures::unpack(packet)?;
            }
            Opcode::SUPPORTED_FEATURES => {
                Features::unpack(packet)?;
            }
            Opcode::CLIENT_VERSION => {
                let ctx = context.read().await;
                let config = Config::get(&ctx)?;
                let [major, minor, build, revision] = config.game.version;
                let reply = ClientVersion {
                    version: format!("{major}.{minor}.{build}.{revision}").into(),
                };
                return Ok(vec![packets(vec![reply.pack()?])]);
            }
            Opcode::LOGIN_COMPLETE => {
                return Ok(vec![
                    HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(|ctx| {
                        ctx.insert(InWorld);
                    })))]),
                    HandlerOutput::Requests(vec![Request::Ready]),
                    message(MsgType::Success, "Entered the UO world".into()),
                ]);
            }
            Opcode::LOGOUT_ACK => {
                return Ok(vec![HandlerOutput::Requests(vec![Request::Drop(
                    super::PLUGIN_LABEL,
                )])]);
            }
            _ => {}
        }
        Ok(vec![])
    }
}
