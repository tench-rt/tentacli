use super::frame::{self, SAFE_FIELDS, TAG_LEN};
use super::lobby::{JOIN_BODY, LOBBY_SLOTS, Session};
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct PacketReader;

impl BytesRead for PacketReader {
    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> anyhow::Result<Packet> {
        Ok(frame::read(buffer, PacketType::Incoming))
    }
}

struct Payload<'a> {
    tag: &'a str,
    envelope: Option<&'a [u8]>,
    data: &'a [u8],
}

impl<'a> Payload<'a> {
    fn from_packet(packet: &'a Packet) -> Option<Self> {
        let tag = frame::tag(&packet.metadata.opcode)?;
        let body = packet.content.body.as_slice();
        let (envelope, data) = if frame::reliable(&packet.metadata.opcode) {
            let (header, data) = body.split_at_checked(SAFE_FIELDS)?;
            (Some(header), data)
        } else {
            (None, body)
        };
        Some(Self {
            tag,
            envelope,
            data,
        })
    }
}

#[derive(Default)]
pub struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            packet.metadata.packet_type == PacketType::Outgoing,
            "Expected outgoing packet"
        );
        let payload =
            Payload::from_packet(packet).ok_or_else(|| anyhow::anyhow!("Invalid Barony header"))?;
        anyhow::ensure!(
            observer_packet(&payload),
            "Packet is not allowed by the Barony session"
        );

        let mut bytes = Vec::with_capacity(packet.content.body.len() + 2 * TAG_LEN);
        if let Some(envelope) = payload.envelope {
            bytes.extend_from_slice(Opcode::SAFE.as_bytes());
            bytes.extend_from_slice(envelope);
        }
        bytes.extend_from_slice(payload.tag.as_bytes());
        bytes.extend_from_slice(payload.data);
        Ok(bytes)
    }

    fn disconnect_datagram(&self, ctx: &CtxMap) -> Option<Vec<u8>> {
        ctx.get::<Session>()?.disconnect_datagram()
    }
}

// Only protocol maintenance may leave the client.
fn observer_packet(payload: &Payload<'_>) -> bool {
    match (payload.envelope, payload.tag, payload.data) {
        (None, Opcode::JOIN, data) => data.len() == JOIN_BODY,
        // A reliable HELO arrives before slot assignment. Its first GOTP
        // therefore uses 0. Later client SAFE frames use slots 1..3.
        (None, Opcode::GOTP, [player, _, _, _, _]) => usize::from(*player) < LOBBY_SLOTS,
        // All four maintenance messages repeat the SAFE sender after their tag.
        (Some(envelope), tag, [player, fields @ ..])
            if (1..LOBBY_SLOTS as u8).contains(player) && *player == envelope[0] =>
        {
            match tag {
                Opcode::KPAL | Opcode::DISC => fields.is_empty(),
                Opcode::REDY => fields == [1],
                Opcode::PNGR => fields.len() == 4,
                _ => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::{PLAYER, ack, keepalive, safe};
    use super::super::tests::outgoing;
    use super::*;

    fn serialize(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
        let packet = outgoing(bytes)?;
        PacketSerializer.serialize(&packet, &CtxMap::new())
    }

    #[test]
    fn observer_blocks_client_movement() {
        // Client PMOV is 19 bytes. The eight-byte server correction has a different layout.
        let mut movement = b"PMOV".to_vec();
        let level = 3;
        movement.extend([PLAYER, level]);
        let position = [32_i16, 64]; // x = 1, y = 2 in units of 1/32.
        let velocity = [64_i16, 0]; // vx = 0.5, vy = 0 in units of 1/128.
        let angles = [0_i16, 0]; // Yaw and pitch, also scaled by 128.
        for value in position.into_iter().chain(velocity).chain(angles) {
            movement.extend(value.to_be_bytes());
        }
        movement.push(0); // Regular level.
        assert_eq!(movement.len(), 19);
        let packet = outgoing(&movement).unwrap();
        let fields: serde_json::Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(fields["opcode_meaning"], "Report player movement");
        assert_eq!(fields["player"], PLAYER);
        assert!(PacketSerializer.serialize(&packet, &CtxMap::new()).is_err());
    }

    #[test]
    fn reliable_delivery_does_not_authorize_chat() {
        // A complete client MSGS carries the sender, a color and NUL-terminated text.
        let mut chat = b"MSGS".to_vec();
        chat.push(PLAYER);
        let white = 0xffff_ffff_u32;
        chat.extend(white.to_be_bytes());
        chat.extend_from_slice(b"Hello\0");
        assert!(serialize(&safe(PLAYER, 42, &chat)).is_err());
    }

    #[test]
    fn keepalive_must_match_the_safe_sender() {
        let other_player = 2;
        let allowed = safe(PLAYER, 42, &keepalive(PLAYER));
        assert_eq!(serialize(&allowed).unwrap(), allowed);
        assert!(serialize(&safe(PLAYER, 42, &keepalive(other_player))).is_err());
    }

    #[test]
    fn first_hello_can_be_acknowledged_before_slot_assignment() {
        let unassigned = 0;
        let reply = ack(unassigned, 42);
        assert_eq!(serialize(&reply).unwrap(), reply);
    }

    #[test]
    fn incomplete_safe_envelopes_cannot_be_sent() {
        let valid = safe(PLAYER, 42, &keepalive(PLAYER));
        for len in 0..valid.len() {
            assert!(serialize(&valid[..len]).is_err(), "accepted {len} bytes");
        }
    }
}
