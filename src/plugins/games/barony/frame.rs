//! UDP framing. A SAFE message has two tags but one displayed body.

use serde_json::{Value, json};
use std::time::Instant;

use super::events::{self, EventTracker};
use super::fields::hex;
use super::opcodes::{Opcode, opcode};
use crate::client::prelude::*;

pub(super) const TAG_LEN: usize = 4;
// SAFE inserts a sender slot and big-endian sequence between the two tags.
pub(super) const SAFE_FIELDS: usize = 1 + 4;
const SAFE_HEADER: usize = TAG_LEN + SAFE_FIELDS;

pub(super) fn read(bytes: &[u8], packet_type: PacketType) -> Packet {
    let outer = opcode(bytes);
    let wrapped = outer == Some(Opcode::SAFE) && bytes.len() >= SAFE_HEADER + TAG_LEN;
    let payload = if wrapped {
        &bytes[SAFE_HEADER..]
    } else {
        bytes
    };
    let tag = opcode(payload);
    // SAFE/HELO has two tags but one body. Keep the sender and sequence
    // contiguous with the inner fields so that offsets match the hex view.
    let mut body = Vec::with_capacity(bytes.len().saturating_sub(TAG_LEN));
    if wrapped {
        body.extend_from_slice(&bytes[TAG_LEN..SAFE_HEADER]);
    }
    body.extend_from_slice(payload.get(TAG_LEN..).unwrap_or_default());
    let name = match (wrapped, tag) {
        (true, tag) => format!("{}/{}", Opcode::SAFE, tag.unwrap_or("UNKNOWN")),
        (false, tag) => tag.unwrap_or("UNKNOWN").to_owned(),
    };
    let mut packet = Packet::default();
    packet.set_type(packet_type);
    packet.set_opcode(match tag {
        Some(_) => PacketOpcode::Text(name.clone()),
        None => {
            // Keep even short and non-printable headers in the recording.
            let mut raw = Vec::new();
            if wrapped {
                raw.extend_from_slice(Opcode::SAFE.as_bytes());
            }
            raw.extend_from_slice(&payload[..TAG_LEN.min(payload.len())]);
            PacketOpcode::Raw(raw)
        }
    });
    packet.set_packet_name(name);
    packet.set_packet_size(bytes.len());
    packet.set_body(body);
    packet
}

pub(super) fn reliable(opcode: &PacketOpcode) -> bool {
    match opcode {
        PacketOpcode::Text(name) => name
            .split_once('/')
            .is_some_and(|(outer, inner)| outer == Opcode::SAFE && inner.len() == TAG_LEN),
        PacketOpcode::Raw(raw) => {
            raw.len() == 2 * TAG_LEN && raw.starts_with(Opcode::SAFE.as_bytes())
        }
        _ => false,
    }
}

pub(super) fn tag(opcode: &PacketOpcode) -> Option<&str> {
    let PacketOpcode::Text(name) = opcode else {
        return None;
    };
    if name.len() == TAG_LEN {
        return Some(name);
    }
    let (outer, inner) = name.split_once('/')?;
    (outer == Opcode::SAFE && inner.len() == TAG_LEN).then_some(inner)
}

pub(super) fn body_len(packet: &Packet) -> usize {
    if reliable(&packet.metadata.opcode) {
        packet.content.body.len().saturating_sub(SAFE_FIELDS)
    } else {
        packet.content.body.len()
    }
}

// Decode against the inner body, just as a bare packet would be decoded.
// Preserve the complete datagram body for the hex viewer and TEN playback.
pub(super) fn unpack<T>(
    packet: &mut Packet,
    parse: impl FnOnce(&mut Packet) -> anyhow::Result<T>,
) -> anyhow::Result<Option<T>> {
    let mut inner = Packet::default();
    let wrapped = reliable(&packet.metadata.opcode);
    let target = if wrapped {
        let Some(data) = packet.content.body.get(SAFE_FIELDS..) else {
            return Ok(None);
        };
        inner.set_body(data.to_vec());
        &mut inner
    } else {
        &mut *packet
    };
    let Ok(result) = parse(target) else {
        // An unknown layout must stay inspectable, even inside a reliable frame.
        return Ok(None);
    };
    // A longer fixed-size packet may be a different protocol version.
    let consumed = target
        .metadata
        .offsets_info
        .values()
        .map(|m| m.offset + m.size)
        .max()
        .unwrap_or(0);
    if consumed != target.content.body.len() {
        target.content.json.clear();
        target.metadata.offsets_info.clear();
        return Ok(None);
    }
    if wrapped {
        let mut header: Value = serde_json::from_str(&packet.content.json)?;
        header["packet"] = serde_json::from_str(&inner.content.json)?;
        packet.set_json(serialize_packet_json(&header)?);
        for (path, mut range) in inner.metadata.offsets_info {
            range.offset += SAFE_FIELDS;
            packet
                .metadata
                .offsets_info
                .insert(format!("packet/{path}"), range);
        }
        // Keep duplicate and non-host frames visible without reapplying a
        // handshake or replying to a probe a second time.
        if header["sender"] != 0 || header["retransmission"] == true {
            return Ok(None);
        }
    }
    Ok(Some(result))
}

fn fields(packet: &mut Packet, tag: Option<&str>, row: &mut Value, start: usize) {
    let bytes = &packet.content.body[start..];
    if row.is_null() {
        *row = if tag.is_some() {
            json!({"decoded": false})
        } else {
            json!({"decode_error": "Missing or non-ASCII opcode"})
        };
        if !bytes.is_empty() {
            row["payload_hex"] = json!(hex(bytes));
            let path = if start == 0 {
                "payload_hex"
            } else {
                "packet/payload_hex"
            };
            packet.metadata.offsets_info.insert(
                path.into(),
                MetadataValue {
                    offset: start,
                    size: bytes.len(),
                },
            );
        }
    }
    if let Some(tag) = tag {
        row["size"] = json!(bytes.len() + TAG_LEN);
        if let Some(meaning) = Opcode::opcode_meaning(tag, packet.metadata.packet_type) {
            row["opcode_meaning"] = json!(meaning);
        }
    }
}

/// Add computed fields only after the typed handler has provided its byte ranges.
pub(super) fn describe(
    packet: &mut Packet,
    tracker: Option<&mut EventTracker>,
    now: Instant,
) -> anyhow::Result<bool> {
    let mut value = if packet.content.json.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&packet.content.json)?
    };
    let opcode = packet.metadata.opcode.clone();
    let tag = tag(&opcode);
    if reliable(&opcode) && packet.content.body.len() >= SAFE_FIELDS {
        value["size"] = json!(packet.metadata.packet_size);
        value["opcode_meaning"] = json!(Opcode::opcode_meaning(
            Opcode::SAFE,
            packet.metadata.packet_type
        ));
        fields(packet, tag, &mut value["packet"], SAFE_FIELDS);
    } else {
        fields(packet, tag, &mut value, 0);
    }
    let mut changed = false;
    if let Some(tag) = tag {
        if let Some(tracker) = tracker {
            changed = tracker.observe(tag, &mut value, now);
        } else {
            events::describe(tag, &mut value, packet.metadata.packet_type);
        }
    }
    packet.set_json(serialize_packet_json(&value)?);
    Ok(changed)
}

pub(super) fn outgoing(packet: &mut Packet) -> anyhow::Result<()> {
    packet.set_packet_size(TAG_LEN + packet.content.body.len());
    describe(packet, None, Instant::now()).map(drop)
}
