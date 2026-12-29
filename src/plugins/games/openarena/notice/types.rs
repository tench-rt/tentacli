use serde_json::json;

use crate::client::prelude::*;
use crate::plugins::games::openarena::connection::field;

pub(super) fn read_text(packet: &mut Packet) -> anyhow::Result<String> {
    // Strip terminators and controls for display while preserving the original byte span for
    // hex selection.
    let text: String = String::from_utf8_lossy(&packet.content.body)
        .trim_end_matches('\0')
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n')
        .collect();
    field(packet, "text", 0, packet.content.body.len());
    packet.set_json(serialize_packet_json(&json!({"text": text}))?);
    Ok(text)
}
