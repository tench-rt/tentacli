use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::Cursor;
use std::time::Instant;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::events::{EventTracker, observation_time};
use crate::plugins::games::barony::frame::{self, SAFE_FIELDS, TAG_LEN};
use crate::plugins::games::barony::lobby::Session;
use crate::plugins::games::barony::opcodes::Opcode;

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(big)]
struct Header {
    // Originating lobby slot. Sequence numbers are scoped to this sender.
    sender: u8,
    // SAFE delivery ID used for duplicate detection, independent of the inner packet.
    sequence: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(GOTP)]
#[opcode(Text(Opcode::GOTP.into()))]
#[bw(big)]
struct Acknowledge {
    // Our slot in the reply. A lobby handshake can still be waiting for its assignment.
    player: u8,
    // Echo the incoming SAFE sequence even if its contents were already processed.
    sequence: u32,
}

pub(in crate::plugins::games::barony) fn wrap(
    mut packet: Packet,
    sender: u8,
    sequence: u32,
) -> anyhow::Result<Packet> {
    let header = Header { sender, sequence };
    let mut body = Cursor::new(Vec::with_capacity(SAFE_FIELDS + packet.content.body.len()));
    header.write_be(&mut body)?;
    body.get_mut().extend_from_slice(&packet.content.body);
    let name = format!("{}/{}", Opcode::SAFE, packet.metadata.packet_name);
    let mut offsets = header.extract_metadata();
    for (path, mut range) in packet.metadata.offsets_info.drain() {
        range.offset += SAFE_FIELDS;
        offsets.insert(format!("packet/{path}"), range);
    }
    let inner: Value = serde_json::from_str(&packet.content.json)?;
    packet.set_json(serialize_packet_json(
        &json!({"sender":sender,"sequence":sequence,"packet":inner}),
    )?);
    packet.set_body(body.into_inner());
    packet.set_offset_info(offsets);
    packet.set_opcode(name.clone().into());
    packet.set_packet_name(name);
    packet.set_packet_size(packet.content.body.len() + 2 * TAG_LEN);
    frame::describe(&mut packet, None, Instant::now())?;
    Ok(packet)
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if packet.content.body.len() < SAFE_FIELDS {
            return Ok(vec![]);
        }
        let header = Header::unpack(packet)?;
        let mut ctx = context.write().await;
        let now = observation_time(&mut ctx);
        if let Some(tracker) = ctx.get_mut::<EventTracker>()
            && tracker.repeated(header.sender, header.sequence, now)
        {
            packet.set_json(serialize_packet_json(&json!({
                "sender": header.sender, "sequence": header.sequence, "retransmission": true
            }))?);
        }
        // Only a live session can answer a host. Slot zero is also used
        // before HELO assigns the client its own slot.
        if header.sender == 0
            && let Some(session) = ctx.get::<Session>()
        {
            let mut receipt = Acknowledge {
                player: session.player.unwrap_or(0),
                sequence: header.sequence,
            }
            .pack()?;
            frame::outgoing(&mut receipt)?;
            return Ok(vec![HandlerOutput::Packets(vec![receipt])]);
        }
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    if packet.content.body.len() >= SAFE_FIELDS {
        Header::unpack(packet)?;
    }
    Ok(())
}
