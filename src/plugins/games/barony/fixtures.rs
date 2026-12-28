//! Independent wire examples. Use explicit tags so a typo in a production
//! constant cannot silently change both the encoder and the expected bytes.

pub(super) const HOST: u8 = 0;
pub(super) const PLAYER: u8 = 1;

pub(super) fn safe(sender: u8, sequence: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"SAFE".to_vec();
    bytes.push(sender);
    bytes.extend_from_slice(&sequence.to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

pub(super) fn ack(player: u8, sequence: u32) -> Vec<u8> {
    let mut bytes = b"GOTP".to_vec();
    bytes.push(player);
    bytes.extend_from_slice(&sequence.to_be_bytes());
    bytes
}

pub(super) fn keepalive(player: u8) -> Vec<u8> {
    let mut bytes = b"KPAL".to_vec();
    bytes.push(player);
    bytes
}

pub(super) fn ready(player: u8) -> Vec<u8> {
    let mut bytes = b"REDY".to_vec();
    bytes.extend([player, 1]); // Ready flag.
    bytes
}

pub(crate) fn entity(uid: u32, sprite: u16, x: i16, skill_2: u32, tick: u32) -> Vec<u8> {
    let mut packet = b"ENTU".to_vec();
    packet.extend(uid.to_be_bytes());
    packet.extend(sprite.to_be_bytes());
    for coordinate in [x, 12, -1_i16] {
        packet.extend((coordinate * 32).to_be_bytes());
    }
    packet.extend([1, 1, 128, 128, 128]); // Size and unit scale.
    packet.extend([0; 9]); // Three angles and three focal offsets.
    packet.extend(skill_2.to_be_bytes());
    packet.extend([0; 2]); // Flags 0..15.
    packet.extend(tick.to_be_bytes());
    packet.extend([0; 7]); // Velocity and flags 16..23.
    packet
}

pub(crate) fn skill(uid: u32, index: u8, value: u32) -> Vec<u8> {
    let mut packet = b"ENTS".to_vec();
    packet.extend(uid.to_be_bytes());
    packet.push(index);
    packet.extend(value.to_be_bytes());
    packet
}
