mod chat;
mod item;
mod mobile;
mod skills;
#[cfg(test)]
mod tests;

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::opcodes::Opcode;

pub struct WorldProcessor;

impl Processor for WorldProcessor {
    fn inspect_outgoing(&self, packet: &mut Packet, ctx: &CtxMap) -> anyhow::Result<()> {
        let PacketOpcode::U8(opcode) = packet.metadata.opcode else {
            return Ok(());
        };
        if !super::activity::is_request(opcode) {
            return Ok(());
        }
        let config = Config::get(ctx)?;
        // The frame reader sets a size-only JSON object before field decoding.
        if packet.metadata.offsets_info.is_empty() || packet.content.json.is_empty() {
            crate::plugins::games::uo::protocol::inspect(packet, config)?;
        }
        if let Some(inspector) = ctx.get::<Inspector>() {
            inspector.annotate(packet, config)?;
        }
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        match u8::try_from(opcode)? {
            Opcode::CHARACTER_LIST
            | Opcode::LOGIN_REJECT
            | Opcode::POPUP_MESSAGE
            | Opcode::SUPPORTED_FEATURES
            | Opcode::LOGIN_COMPLETE => Ok(vec![]),
            _ => Ok(vec![Box::new(Handler)]),
        }
    }
}

pub struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        crate::plugins::games::uo::protocol::inspect_incoming(packet, &config)?;

        let changes = Inspector::annotate_incoming(&context, packet, &config).await?;

        let Some(changes) = changes else {
            return Ok(vec![]);
        };

        let update = Request::SetContext(Some(Box::new(move |ctx| {
            if let Some(inspector) = ctx.get_mut::<Inspector>() {
                inspector.apply(changes);
            }
        })));

        Ok(vec![HandlerOutput::Requests(vec![update])])
    }
}

pub fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
    match u8::try_from(&packet.metadata.opcode)? {
        Opcode::PING => {
            Ping::unpack(packet)?;
        }
        Opcode::MOBILE_UPDATE => {
            mobile::MobileUpdate::unpack(packet)?;
        }
        Opcode::MOBILE_INCOMING if config.game.version >= [7, 0, 33, 1] => {
            mobile::MobileIncoming::unpack(packet)?;
        }
        Opcode::MOBILE_MOVING => {
            mobile::Mobile::unpack(packet)?;
        }
        Opcode::MOBILE_STATUS => {
            mobile::Status::unpack(packet)?;
        }
        Opcode::UPDATE_HITS | Opcode::UPDATE_MANA | Opcode::UPDATE_STAMINA => {
            mobile::Attribute::unpack(packet)?;
        }
        Opcode::MOBILE_ATTRIBUTES => {
            mobile::Attributes::unpack(packet)?;
        }
        Opcode::REMOVE_OBJECT | Opcode::ATTACK_TARGET => {
            Object::unpack(packet)?;
        }
        Opcode::WORLD_ITEM_SA => {
            item::WorldItem::unpack(packet)?;
        }
        Opcode::EQUIP_ITEM => {
            item::EquipItem::unpack(packet)?;
        }
        Opcode::CONTAINER_ITEM if config.game.version >= [6, 0, 1, 7] => {
            item::ContainerUpdate::unpack(packet)?;
        }
        Opcode::CONTAINER_ITEM => {
            item::LegacyContainerUpdate::unpack(packet)?;
        }
        Opcode::CONTAINER_CONTENTS if config.game.version >= [6, 0, 1, 7] => {
            item::ContainerContents::unpack(packet)?;
        }
        Opcode::CONTAINER_CONTENTS => {
            item::LegacyContainerContents::unpack(packet)?;
        }
        Opcode::GAME_TIME => {
            GameTime::unpack(packet)?;
        }
        Opcode::SEASON => {
            Season::unpack(packet)?;
        }
        Opcode::GLOBAL_LIGHT => {
            Light::unpack(packet)?;
        }
        Opcode::PERSONAL_LIGHT => {
            PersonalLight::unpack(packet)?;
        }
        Opcode::WAR_MODE => {
            WarMode::unpack(packet)?;
        }
        Opcode::SERVER_CHANGE => {
            ServerChange::unpack(packet)?;
        }
        Opcode::PLAY_MUSIC => {
            PlayMusic::unpack(packet)?;
        }
        Opcode::PLAY_SOUND => {
            PlaySound::unpack(packet)?;
        }
        Opcode::DAMAGE => {
            mobile::Damage::unpack(packet)?;
        }
        Opcode::MOBILE_ANIMATION => {
            mobile::MobileAnimation::unpack(packet)?;
        }
        Opcode::HEALTH_BAR => {
            mobile::HealthBar::unpack(packet)?;
        }
        Opcode::PROPERTY_LIST_INFO => {
            item::PropertyListInfo::unpack(packet)?;
        }
        Opcode::SKILLS => {
            skills::Skills::unpack(packet)?;
        }
        Opcode::ASCII_MESSAGE => {
            chat::AsciiMessage::unpack(packet)?;
        }
        Opcode::UNICODE_MESSAGE => {
            chat::UnicodeMessage::unpack(packet)?;
        }
        Opcode::LOCALIZED_MESSAGE => {
            chat::LocalizedMessage::unpack(packet)?;
        }
        _ => crate::plugins::games::uo::protocol::inspect(packet, config)?,
    }
    Ok(())
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ping {
    sequence: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Object {
    serial: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GameTime {
    hour: u8,
    minute: u8,
    second: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Season {
    season: u8,
    play_sound: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Light {
    level: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct WarMode {
    enabled: u8,
    reserved: [u8; 3],
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PersonalLight {
    serial: u32,
    level: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ServerChange {
    x: u16,
    y: u16,
    z: i16,
    reserved: u8,
    map_x: u16,
    map_y: u16,
    map_width: u16,
    map_height: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PlayMusic {
    track: i16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PlaySound {
    playback_mode: u8,
    sound: u16,
    volume: u16,
    x: u16,
    y: u16,
    z: i16,
}
