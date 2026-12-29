use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The server appends an individual name and town variant to the slot
    // used in the client request. The variant is not the NPC's net type.
    npc_slot: u16,
    given_name: Text,
    variation: i32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(TOWN_NPC_INFO)]
#[opcode(U8(Opcode::TOWN_NPC_INFO))]
#[bw(little)]
pub(super) struct Request {
    pub npc_slot: u16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            if let Ok(slot) = u8::try_from(incoming.npc_slot) {
                let key = Key::Npc(slot);
                if !incoming.given_name.0.trim().is_empty() {
                    let given = &incoming.given_name.0;
                    row["name"] = match world.get(key).and_then(|npc| npc["species"].as_str()) {
                        Some(species) => format!("{given} ({species})"),
                        None => given.clone(),
                    }
                    .into();
                }
                world.update(key, row);
            }
        })
        .await
    }
}
