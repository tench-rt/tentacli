use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::types::{Float, Int, Vector3};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    fields::{Compact, Text},
    opcodes::{Create, Opcode},
};

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_CREATE)]
#[opcode(U8(Opcode::REQUEST_CREATE))]
#[bw(little)]
struct Outgoing {
    // TNManager.CreateEx(path) uses the 0xffff prefab table sentinel.
    // The request carries a lifetime, WWServer assigns the UID in its reply.
    prefab_index: u16,
    lifetime: u8,
    prefab: Text,
    call_id: u8,
    argument_count: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    arguments: Option<Ship>,
}

#[derive(BinWrite, Serialize, FieldsMetadata)]
struct Ship {
    // RCC 22 uses the host's world-space position and yaw about +Y in degrees.
    position: Vector3,
    yaw: Float,
    faction_id: Int,
}

// TNManager.GetFlag returns 2 for a network object owned by a connection.
// Both creations disappear when the owning player leaves the channel.
const TEMPORARY: u8 = 2;

pub(crate) fn request_player() -> anyhow::Result<Packet> {
    Outgoing {
        prefab_index: u16::MAX,
        lifetime: TEMPORARY,
        prefab: Text("Prefabs/Player".into()),
        call_id: Create::PREFAB as u8,
        argument_count: 0,
        arguments: None,
    }
    .pack()
}

pub(crate) fn request_ship(position: [f32; 3], yaw: f32, faction: i32) -> anyhow::Result<Packet> {
    Outgoing {
        prefab_index: u16::MAX,
        lifetime: TEMPORARY,
        prefab: Text("Ships/Sloop".into()),
        call_id: Create::PLAYER_SHIP as u8,
        argument_count: 3,
        arguments: Some(Ship {
            position: position.into(),
            yaw: yaw.into(),
            faction_id: faction.into(),
        }),
    }
    .pack()
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // TcpPlayer.FinishJoiningChannel can reassign orphaned creations to
    // the current host. Only player ships use this ID as a captain.
    creator_id: i32,
    prefab_index: u16,
    uid: u32,
    // TNManager.OnCreateObject loads a path when no prefab table is used.
    #[br(if(prefab_index==u16::MAX))]
    prefab: Option<Text>,
    call_id: u8,
    argument_count: Compact,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let header = Incoming::unpack(packet)?;
        anyhow::ensure!(header.uid <= 0xff_ffff, "Invalid Windward TNObject UID");
        super::dispatch(packet, context, PacketOpcode::U16(header.call_id.into())).await
    }
}
