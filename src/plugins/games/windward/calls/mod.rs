mod broadcast;
mod by_name;
mod create;
mod destroy;
mod forward;
mod other;
mod saved;
mod target_saved;
mod targeted;
mod types;

pub(super) use create::{request_player, request_ship};
pub(super) use types::{
    Byte, Flag, Float, Int, Long, Rotation, StringArg, UInt, Uid, Vector2, Vector3, arguments,
    create as spawn, position, target, uid, update,
};

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Opcode;

// GamePlayer.SetUserData is saved for late joiners. The other three
// reports can carry Steam identifiers, machine IDs or network addresses.
pub(super) fn account_data(method: &str) -> bool {
    matches!(method, "SetUserData" | "PC2" | "OnWhoRP2" | "CW")
}

pub(super) fn recordable(opcode: u8, body: &[u8]) -> bool {
    use super::fields::Text;
    use binrw::BinRead;
    use std::io::Cursor;

    // Capture::prepare runs before dispatch. Look only at the packed
    // selector and the optional method name, never inside the arguments.
    let mut cursor = Cursor::new(body);
    match opcode {
        Opcode::FORWARD_TO_PLAYER | Opcode::FORWARD_TO_PLAYER_SAVED => cursor.set_position(4),
        Opcode::FORWARD_BY_NAME => {
            if Text::read_le(&mut cursor).is_err() {
                return false;
            }
        }
        Opcode::FORWARD_TO_HOST
        | Opcode::FORWARD_TO_ALL
        | Opcode::FORWARD_TO_OTHERS
        | Opcode::FORWARD_TO_ALL_SAVED
        | Opcode::FORWARD_TO_OTHERS_SAVED
        | Opcode::BROADCAST
        | Opcode::BROADCAST_ADMIN => {}
        _ => return true,
    }
    match u32::read_le(&mut cursor) {
        Ok(uid) if uid & 0xff == 0 => {
            Text::read_le(&mut cursor).is_ok_and(|name| !account_data(&name.0))
        }
        Ok(_) => true,
        Err(_) => false,
    }
}

pub(super) struct CallProcessor;

impl Processor for CallProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::RESPONSE_CREATE) => vec![Box::new(create::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_DESTROY) => vec![Box::new(destroy::Handler)],
            PacketOpcode::U8(Opcode::FORWARD_TO_PLAYER) => vec![Box::new(targeted::Handler)],
            PacketOpcode::U8(Opcode::FORWARD_TO_ALL_SAVED | Opcode::FORWARD_TO_OTHERS_SAVED) => {
                vec![Box::new(saved::Handler)]
            }
            PacketOpcode::U8(Opcode::BROADCAST | Opcode::BROADCAST_ADMIN) => {
                vec![Box::new(broadcast::Handler)]
            }
            PacketOpcode::U8(Opcode::FORWARD_BY_NAME) => vec![Box::new(by_name::Handler)],
            PacketOpcode::U8(Opcode::FORWARD_TO_PLAYER_SAVED) => {
                vec![Box::new(target_saved::Handler)]
            }
            PacketOpcode::U8(
                Opcode::FORWARD_TO_HOST | Opcode::FORWARD_TO_ALL | Opcode::FORWARD_TO_OTHERS,
            ) => vec![Box::new(forward::Handler)],
            _ => vec![],
        })
    }
}

fn route(selector: &PacketOpcode, ctx: &CtxMap) -> anyhow::Result<Option<Box<dyn PacketHandler>>> {
    let processors: [&mut dyn Processor; 7] = [
        &mut super::creation::CreationProcessor,
        &mut super::movement::MovementProcessor,
        &mut super::combat::CombatProcessor,
        &mut super::territory::TerritoryProcessor,
        &mut super::map::MapProcessor,
        &mut super::avatar::AvatarProcessor,
        &mut super::chat::ChatProcessor,
    ];
    let mut handler = None;
    for processor in processors {
        for candidate in processor.get_handlers(selector, ctx)? {
            anyhow::ensure!(
                handler.is_none(),
                "Ambiguous Windward selector {selector:?}"
            );
            handler = Some(candidate);
        }
    }
    Ok(handler)
}

// Every TNet envelope contains one remote call. Keep the outer opcode for
// recording and dispatch the nested selector in its own namespace. A saved
// call and its live equivalent share the gameplay handler and cursor.
async fn dispatch(
    packet: &mut Packet,
    context: crate::client::SharedContext,
    selector: PacketOpcode,
) -> anyhow::Result<Vec<HandlerOutput>> {
    use crate::plugins::games::windward::opcodes;
    if let Some((name, meaning)) = opcodes::describe(&selector) {
        packet.metadata.packet_name.push_str(" / ");
        packet.metadata.packet_name.push_str(name);
        let mut row: serde_json::Value = serde_json::from_str(&packet.content.json)?;
        row["opcode_meaning"] = meaning.into();
        packet.set_json(serialize_packet_json(&row)?);
    }
    let handler = {
        let ctx = context.read().await;
        route(&selector, &ctx)?
    };
    if let Some(mut handler) = handler {
        handler.handle(packet, context).await
    } else {
        other::Handler.handle(packet, context).await
    }
}

#[cfg(test)]
#[test]
fn windward_every_rcc_and_rfc_has_one_gameplay_handler() -> anyhow::Result<()> {
    use super::opcodes::{self, Call, Create, Method};
    let ctx = CtxMap::new();
    let selectors = Create::ALL
        .iter()
        .copied()
        .map(PacketOpcode::U16)
        .chain(Call::ALL.iter().copied().map(PacketOpcode::U8))
        .chain(
            Method::ALL
                .iter()
                .map(|name| PacketOpcode::Text((*name).to_owned())),
        );
    for selector in selectors {
        assert!(route(&selector, &ctx)?.is_some(), "{selector:?}");
        let (_, meaning) = opcodes::describe(&selector).unwrap();
        assert!(!meaning.is_empty());
    }
    Ok(())
}
