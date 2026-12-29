use super::super::network::OOB;
use super::super::opcodes::Connectionless;
use crate::client::prelude::*;

pub(super) fn outgoing(command: &'static str, args: &str) -> Packet {
    with_ticket(command, args, &[])
}

pub(super) fn with_ticket(command: &'static str, args: &str, ticket: &[u8]) -> Packet {
    let mut packet = Packet::default();
    packet.set_type(PacketType::Outgoing);
    packet.set_opcode(command.into());
    packet.set_packet_name(Connectionless::get_opcode_name(command).unwrap().into());
    let mut wire = OOB.to_vec();
    wire.extend_from_slice(command.as_bytes());
    if !args.is_empty() {
        wire.push(b' ');
        wire.extend_from_slice(args.as_bytes());
    }
    wire.push(b'\n');
    // HLDS reads binary authentication data immediately after the line.
    // The serializer consumes this copy before publishing the packet.
    wire.extend_from_slice(ticket);
    packet.set_encoded_body(wire);
    packet
}

pub(super) fn text(packet: &mut Packet, key: &str) -> String {
    let body = &packet.content.body;
    let value = String::from_utf8_lossy(body.split(|b| *b == 0).next().unwrap_or_default())
        .trim()
        .to_owned();
    packet.metadata.offsets_info.insert(
        key.into(),
        MetadataValue {
            offset: 0,
            size: body.len(),
        },
    );
    packet.set_json(serde_json::json!({(key): &value}).to_string());
    value
}
