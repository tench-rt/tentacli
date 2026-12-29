use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use std::time::Instant;

use super::super::{frame, opcodes::Opcode};
use super::{LOBBY_SLOTS, Session};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::PaddedText;

// A successful four-player HELO has a 32-bit slot followed by four 38-byte
// records, even when some of the lobby slots are disconnected.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Slot assigned to this client. Slot zero is occupied by the host.
    player: u32,
    // Order is significant. Each array index is the player slot used in subsequent messages.
    players: [LobbyPlayer; LOBBY_SLOTS],
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct LobbyPlayer {
    // An unused slot still consumes a complete roster record.
    disconnected: u8,
    // Host lock on joining this slot, independent of whether someone occupies it.
    locked: u8,
    class: u8,
    sex: u8,
    // Cosmetic variant. HELO separates it from the following race byte.
    appearance: u8,
    race: u8,
    name: PaddedText<32>,
}

// Rejections stop at the result code instead of carrying the roster.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Rejected {
    // Rejection reason in the same four bytes that would otherwise assign the player slot.
    result: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REDY)]
#[opcode(Text(Opcode::REDY.into()))]
#[bw(big)]
struct Outgoing {
    player: u8,
    // REDY follows a successful HELO. A value of 1 marks our assigned slot ready.
    ready: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if frame::body_len(packet) == 4 {
            if let Some(Rejected { result: code }) = frame::unpack(packet, Rejected::unpack)?
                && let Some(session) = context.write().await.get_mut::<Session>()
                && session.player.is_none()
            {
                // v5.0.2 reserves 0..MAXPLAYERS for valid slots. The rejection
                // codes start at MAXPLAYERS (4 for this lobby layout).
                let reason = match code {
                    4 => "Lobby is full or slot unavailable",
                    5 => "Game version mismatch",
                    6 => "Host is not loading a savegame",
                    7 => "Host requires a savegame",
                    8 => "Incompatible savegame",
                    9 => "Incompatible map seed",
                    10 => "Incompatible lobby key",
                    _ => "Join rejected",
                };
                session.close(format!("Barony HELO {code}: {reason}"));
            }
            return Ok(vec![]);
        }

        let Some(hello) = frame::unpack(packet, Incoming::unpack)? else {
            return Ok(vec![]);
        };
        let mut ctx = context.write().await;
        // TEN replay has no live lobby. It must never generate a ready request.
        let Some(session) = ctx.get_mut::<Session>() else {
            return Ok(vec![]);
        };
        if session.player.is_some()
            || session.close_at.is_some()
            || !(1..LOBBY_SLOTS as u32).contains(&hello.player)
        {
            return Ok(vec![]);
        }
        let player = hello.player as u8;
        let now = Instant::now();
        session.player = Some(player);
        session.next_keepalive = now;
        let ready = session.safe(Outgoing { player, ready: 1 }.pack()?, now)?;
        Ok(vec![
            HandlerOutput::Requests(vec![Request::Ready]),
            HandlerOutput::Packets(vec![ready]),
            HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Success,
                text: format!("Joined Barony lobby as player {player}"),
            }]),
        ])
    }
}
