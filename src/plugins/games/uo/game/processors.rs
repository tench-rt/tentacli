use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::protocol::{self, Fields};

use super::{
    books, character, chat, combat, dialog, editing, effects, environment, extension, item, map,
    mobile, movement, resource, session, skills, sound, support, timing, trade,
};

// Standalone frame inspection uses the same opcode routes and layouts as
// the live client. Only the live handler may change the object inspector.
pub(super) trait Inspect: PacketHandler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()>;

    fn shared_fields(&self, _: &mut Fields, _: u8, _: bool) -> anyhow::Result<bool> {
        Ok(false)
    }
}

// UO reuses some IDs in both directions. The Fields cursor also writes these
// layouts when protocol::encode builds a request from named fields.
pub(super) trait SharedLayout: PacketHandler {
    fn fields(&self, fields: &mut Fields, opcode: u8, outgoing: bool) -> anyhow::Result<()>;
}

impl<T: SharedLayout> Inspect for T {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, opcode| self.fields(f, opcode, false))
    }

    fn shared_fields(&self, f: &mut Fields, opcode: u8, outgoing: bool) -> anyhow::Result<bool> {
        self.fields(f, opcode, outgoing)?;
        Ok(true)
    }
}

pub(super) async fn observe(
    packet: &mut Packet,
    context: SharedContext,
    config: &Config,
) -> anyhow::Result<Vec<HandlerOutput>> {
    let Some(changes) = Inspector::annotate_incoming(&context, packet, config).await? else {
        return Ok(vec![]);
    };

    let update = Request::SetContext(Some(Box::new(move |ctx| {
        if let Some(inspector) = ctx.get_mut::<Inspector>() {
            inspector.apply(changes);
        }
    })));
    Ok(vec![HandlerOutput::Requests(vec![update])])
}

pub(super) fn incoming() -> Vec<Box<dyn Processor>> {
    vec![
        Box::new(mobile::MobileProcessor),
        Box::new(movement::MovementProcessor),
        Box::new(item::ItemProcessor),
        Box::new(skills::SkillProcessor),
        Box::new(combat::CombatProcessor),
        Box::new(effects::EffectProcessor),
        Box::new(environment::EnvironmentProcessor),
        Box::new(sound::SoundProcessor),
        Box::new(chat::ChatProcessor),
        Box::new(trade::TradeProcessor),
        Box::new(dialog::DialogProcessor),
        Box::new(books::BookProcessor),
        Box::new(map::MapProcessor),
        Box::new(character::CharacterProcessor),
        Box::new(timing::TimingProcessor),
        Box::new(support::SupportProcessor),
        Box::new(session::SessionProcessor),
        Box::new(extension::ExtensionProcessor),
        Box::new(resource::ResourceProcessor),
        Box::new(editing::EditorProcessor),
    ]
}

fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    [
        mobile::handler,
        movement::handler,
        item::handler,
        skills::handler,
        combat::handler,
        effects::handler,
        environment::handler,
        sound::handler,
        chat::handler,
        trade::handler,
        dialog::handler,
        books::handler,
        map::handler,
        character::handler,
        timing::handler,
        support::handler,
        session::handler,
        extension::handler,
        resource::handler,
        editing::handler,
    ]
    .into_iter()
    .find_map(|route| route(opcode))
}

pub(super) fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
    if let Some(handler) = handler(u8::try_from(&packet.metadata.opcode)?) {
        handler.decode(packet, config)?;
    }
    Ok(())
}

pub(in crate::plugins::games::uo) fn shared_fields(
    f: &mut Fields,
    opcode: u8,
    outgoing: bool,
) -> anyhow::Result<bool> {
    match handler(opcode) {
        Some(handler) => handler.shared_fields(f, opcode, outgoing),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::uo::opcodes::Opcode;

    #[test]
    fn standalone_and_live_gameplay_routes_agree() -> anyhow::Result<()> {
        // The separate login and initialization processors may send replies.
        // This registry covers only the gameplay layouts shared by both modes.
        let mut processors = incoming();
        let ctx = CtxMap::default();
        for &id in Opcode::ALL {
            let mut live = 0;
            for processor in &mut processors {
                live += processor.get_handlers(&PacketOpcode::U8(id), &ctx)?.len();
            }
            assert_eq!(
                live,
                usize::from(handler(id).is_some()),
                "opcode 0x{id:02X}"
            );
        }
        Ok(())
    }
}
