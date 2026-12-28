//! Barony net.cpp acknowledges a reliable frame before handling the inner
//! packet. Even an unknown tag or a retransmission must receive GOTP.

use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::Cursor;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::events::{EventTracker, observation_time};
use super::frame::{self, SAFE_FIELDS, TAG_LEN};
use super::lobby::Session;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct DeliveryProcessor;

impl Processor for DeliveryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let mut handlers: Vec<Box<dyn PacketHandler>> = Vec::new();
        if frame::reliable(opcode) {
            handlers.push(Box::new(Receipt));
        }
        if frame::tag(opcode) == Some(Opcode::GOTP) {
            handlers.push(Box::new(Confirm));
        }
        Ok(handlers)
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        if frame::reliable(&packet.metadata.opcode) && packet.content.body.len() >= SAFE_FIELDS {
            Header::unpack(packet)?;
        }
        if frame::tag(&packet.metadata.opcode) == Some(Opcode::GOTP) {
            frame::unpack(packet, Confirmation::unpack)?;
        }
        Ok(())
    }
}

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(big)]
struct Header {
    sender: u8,
    sequence: u32,
}

pub(super) fn wrap(mut packet: Packet, sender: u8, sequence: u32) -> anyhow::Result<Packet> {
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
    frame::describe(&mut packet, None, std::time::Instant::now())?;
    Ok(packet)
}

struct Receipt;

#[async_trait]
impl PacketHandler for Receipt {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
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

struct Confirm;

#[async_trait]
impl PacketHandler for Confirm {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if let Some(receipt) = frame::unpack(packet, Confirmation::unpack)?
            // The host acknowledges our stream with bare GOTP only.
            && !frame::reliable(&packet.metadata.opcode)
            && receipt.player == 0
            && let Some(session) = context.write().await.get_mut::<Session>()
        {
            session.confirm(receipt.sequence);
        }
        Ok(vec![])
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Confirmation {
    player: u8,
    sequence: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(GOTP)]
#[opcode(Text(Opcode::GOTP.into()))]
#[bw(big)]
struct Acknowledge {
    player: u8,
    sequence: u32,
}
