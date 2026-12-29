use std::collections::VecDeque;
use std::sync::Arc;

use anyhow::{Result, ensure};
use serde_json::json;

use crate::client::prelude::*;
use crate::plugins::games::openarena::Session;
use crate::plugins::games::openarena::decode::{Offsets, message_end};
use crate::plugins::games::openarena::huffman::Writer;
use crate::plugins::games::openarena::network::{FRAGMENT_SIZE, apply_mask, checksum};
use crate::plugins::games::openarena::opcodes::ClientOpcode as Opcode;

pub(in crate::plugins::games::openarena) fn build(
    session: &Session,
    seq: u32,
    pending: &VecDeque<(u32, Arc<str>)>,
    closing: bool,
) -> Result<Packet> {
    // Client netchan header. The little-endian datagram counter is followed by the qport
    // chosen at connect time.
    let mut body = seq.to_le_bytes().to_vec();
    body.extend(session.qport.to_le_bytes());
    let mut json = json!({"sequence": seq, "qport": session.qport});
    let mut packet = Packet::default();
    packet.set_type(PacketType::Outgoing);
    let mut offsets = Offsets::default();
    offsets
        .bytes
        .insert("sequence".into(), MetadataValue { offset: 0, size: 4 });
    offsets
        .bytes
        .insert("qport".into(), MetadataValue { offset: 4, size: 2 });
    if !session.config.game.legacy {
        let check = checksum(session.challenge, seq);
        body.extend(check.to_le_bytes());
        offsets
            .bytes
            .insert("checksum".into(), MetadataValue { offset: 6, size: 4 });
        json["checksum"] = check.into();
    }
    let mut writer = Writer::default();
    // server_id identifies the current map session. message_ack acknowledges the last server
    // datagram, command_ack the last reliable command inside the stream.
    let server_id = session.game.as_ref().map_or(0, |game| game.server_id);
    for (key, value) in [
        ("server_id", server_id),
        ("message_ack", session.incoming),
        ("command_ack", session.server_command_seq),
    ] {
        let start = writer.decoded.bit;
        writer.bits(value, 32);
        json[key] = value.into();
        offsets.field(key.into(), body.len(), start, writer.decoded.bit);
    }

    let mut commands = Vec::new();
    // Repeat each unacknowledged client command with its original number and NUL-terminated
    // text. Several can precede a single move.
    for (seq, cmd) in pending {
        if *seq <= session.client_ack {
            continue;
        }
        let key = format!("commands/{}", commands.len());
        let start = writer.decoded.bit;
        writer.bits(Opcode::CLC_CLIENT_COMMAND.into(), 8);
        let number = writer.decoded.bit;
        writer.bits(*seq, 32);
        offsets.field(
            format!("{key}/sequence"),
            body.len(),
            number,
            writer.decoded.bit,
        );
        let text = writer.decoded.bit;
        for byte in cmd.bytes().chain([0]) {
            writer.bits(byte.into(), 8);
        }
        offsets.field(format!("{key}/text"), body.len(), text, writer.decoded.bit);
        offsets.field(key, body.len(), start, writer.decoded.bit);
        commands.push(json!({"sequence": seq, "text": cmd.as_ref()}));
    }
    let mut opcode = Opcode::CLC_EOF;
    if !commands.is_empty() {
        json["commands"] = commands.into();
        opcode = Opcode::CLC_CLIENT_COMMAND;
    }

    if session.game.is_some() && !closing {
        // CLC_MOVE lets the server delta against message_ack. Request a full snapshot when
        // that message has no usable state.
        let delta = session
            .snapshots
            .back()
            .is_some_and(|s| s.sequence == session.incoming);
        let movement = if delta {
            Opcode::CLC_MOVE
        } else {
            Opcode::CLC_MOVE_NO_DELTA
        };
        if opcode == Opcode::CLC_EOF {
            opcode = movement;
        }
        // An idle usercmd admits the spectator and acknowledges snapshots.
        // Zero changes means no buttons, angles, movement or weapon selection.
        let start = writer.decoded.bit;
        writer.bits(movement.into(), 8);
        offsets.field(
            "usercmd/delta".into(),
            body.len(),
            start,
            writer.decoded.bit,
        );
        let count = writer.decoded.bit;
        writer.bits(1, 8);
        offsets.field(
            "usercmd/count".into(),
            body.len(),
            count,
            writer.decoded.bit,
        );
        // The time selector is clear for an absolute 32-bit server time.
        let selector = writer.decoded.bit;
        writer.bits(0, 1);
        let time = writer.decoded.bit;
        offsets.field("usercmd/time_is_delta".into(), body.len(), selector, time);
        writer.bits(session.server_time, 32);
        offsets.field(
            "usercmd/server_time_ms".into(),
            body.len(),
            time,
            writer.decoded.bit,
        );
        writer.bits(0, 1);
        offsets.field("usercmd".into(), body.len(), start, writer.decoded.bit);
        offsets.field(
            "usercmd/input_changed".into(),
            body.len(),
            writer.decoded.bit - 1,
            writer.decoded.bit,
        );
        json["usercmd"] = json!({
            "delta": delta,
            "count": 1,
            "time_is_delta": false,
            "server_time_ms": session.server_time,
            "input_changed": false,
        });
    }
    let start = writer.decoded.bit;
    writer.bits(Opcode::CLC_EOF.into(), 8);
    let eof = start..writer.decoded.bit;
    let encoded_bits = writer.encoded.bit;
    let (mut payload, decoded) = writer.finish();
    message_end(
        &mut json,
        &mut offsets,
        "CLC_EOF",
        body.len(),
        eof,
        payload.len() * 8 - encoded_bits,
    );
    if session.config.game.legacy {
        apply_mask(
            &mut payload,
            12,
            session.challenge ^ server_id ^ session.incoming,
            &session.server_command,
        );
    }
    ensure!(
        payload.len() < FRAGMENT_SIZE,
        "OpenArena spectator command exceeds one datagram"
    );
    offsets.apply(&mut packet);
    let mut wire = body.clone();
    wire.extend(payload);
    body.extend(decoded);
    packet.set_encoded_body(wire);
    packet.set_opcode(opcode.into());
    packet.set_packet_name(
        Opcode::get_opcode_name(opcode)
            .unwrap_or("CLIENT_MESSAGE")
            .into(),
    );
    packet.set_body(body);
    packet.set_json(serialize_packet_json(&json)?);
    Ok(packet)
}
