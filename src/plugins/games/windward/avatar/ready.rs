use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, StringArg, Uid},
    fields::Text,
    objects,
    opcodes::{Method, Opcode},
};

#[derive(BinRead, BinWrite, Serialize, FieldsMetadata)]
struct Arguments {
    // GamePlayer.isReadyToRespawn saves the most recent flag on the
    // avatar. "??" is the game's undisclosed country code.
    ready_to_respawn: Flag,
    country: StringArg,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(FORWARD_TO_OTHERS_SAVED)]
#[opcode(U8(Opcode::FORWARD_TO_OTHERS_SAVED))]
#[bw(little)]
struct Outgoing {
    // A named RFC starts with a zero selector and the 24-bit avatar UID.
    function_id: u8,
    uid: Uid,
    method: Text,
    argument_count: u8,
    arguments: Arguments,
}

pub(super) fn request(uid: u32, waiting: bool) -> anyhow::Result<Packet> {
    Outgoing {
        function_id: 0,
        uid: Uid(uid),
        method: Text(Method::READY_TO_RESPAWN.into()),
        argument_count: 2,
        arguments: Arguments {
            ready_to_respawn: u8::from(waiting).into(),
            country: Text("??".into()).into(),
        },
    }
    .pack()
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 2)?;
        objects::record(packet, context, |world, row| {
            calls::update(world, row, "Player");
        })
        .await
    }
}
