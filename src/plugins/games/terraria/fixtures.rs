use super::opcodes::Opcode;

// Length includes the two-byte length itself and the one-byte message ID.
pub(crate) fn frame(opcode: u8, body: &[u8]) -> Vec<u8> {
    let len = u16::try_from(body.len() + 3).unwrap();
    let mut result = len.to_le_bytes().to_vec();
    result.push(opcode);
    result.extend_from_slice(body);
    result
}

pub(crate) fn player(slot: u8, name: &str) -> Vec<u8> {
    let mut body = vec![slot, 0, 0]; // Skin and voice
    body.extend(0f32.to_le_bytes()); // Pitch
    assert!(name.len() < 128);
    body.extend([1, name.len() as u8]); // Hair and single-byte UTF-8 length
    body.extend(name.as_bytes());
    body.extend([0; 4 + 7 * 3 + 3]); // Visibility, RGB and unlock bits
    frame(Opcode::SYNC_PLAYER, &body)
}

pub(crate) fn movement(slot: u8, x: f32) -> Vec<u8> {
    let mut body = vec![slot, 0, 0, 0, 0, 1]; // Standing still, hotbar slot 1
    body.extend(x.to_le_bytes());
    body.extend(24f32.to_le_bytes());
    frame(Opcode::PLAYER_CONTROLS, &body)
}

pub(crate) fn guide(slot: u8, generation: u8, x: f32) -> Vec<u8> {
    let mut body = vec![slot, generation];
    for component in [x, 20., 0., 0.] {
        body.extend(component.to_le_bytes());
    }
    body.extend(255u16.to_le_bytes()); // No player target
    body.extend([0x80, 0]); // Full health, no extra AI values
    body.extend(22i16.to_le_bytes()); // Guide
    frame(Opcode::SYNC_NPC, &body)
}
