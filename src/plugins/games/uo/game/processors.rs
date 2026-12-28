use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::protocol;

use super::{
    books, character, chat, combat, dialog, editing, effects, environment, extension, item, map,
    mobile, movement, resource, session, skills, sound, support, timing, trade,
};

pub(super) struct Decode(pub(super) fn(&mut Packet, &Config) -> anyhow::Result<()>);

#[async_trait]
impl PacketHandler for Decode {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        (self.0)(packet, &config)?;

        let Some(changes) = Inspector::annotate_incoming(&context, packet, &config).await? else {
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

// Use the same routes for live connections and standalone frame inspection.
// A decoder has no login side effects and never sends a client packet.
macro_rules! processors {
    ($($name:ident => $handler:path,)+) => {
        $(
            struct $name;

            impl Processor for $name {
                fn get_handlers(
                    &mut self,
                    opcode: &PacketOpcode,
                    _: &CtxMap,
                ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
                    Ok(match $handler(u8::try_from(opcode)?) {
                        Some(handler) => vec![Box::new(handler)],
                        None => vec![],
                    })
                }
            }
        )+

        pub(super) fn incoming() -> Vec<Box<dyn Processor>> {
            vec![$(Box::new($name)),+]
        }

        pub(super) fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
            let opcode = u8::try_from(&packet.metadata.opcode)?;
            $(
                if let Some(Decode(decode)) = $handler(opcode) {
                    return decode(packet, config);
                }
            )+
            protocol::inspect(packet, config)
        }
    };
}

processors! {
    MobileProcessor => mobile::handler,
    MovementProcessor => movement::handler,
    ItemProcessor => item::handler,
    SkillProcessor => skills::handler,
    CombatProcessor => combat::handler,
    EffectProcessor => effects::handler,
    EnvironmentProcessor => environment::handler,
    SoundProcessor => sound::handler,
    ChatProcessor => chat::handler,
    TradeProcessor => trade::handler,
    DialogProcessor => dialog::handler,
    BookProcessor => books::handler,
    MapProcessor => map::handler,
    CharacterProcessor => character::handler,
    TimingProcessor => timing::handler,
    SupportProcessor => support::handler,
    SessionProcessor => session::handler,
    ExtensionProcessor => extension::handler,
    ResourceProcessor => resource::handler,
    EditorProcessor => editing::handler,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Object {
    serial: u32,
}
