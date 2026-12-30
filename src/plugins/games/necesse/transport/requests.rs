//! Only handshake, synchronization and visibility requests are sent.
use super::super::{config::Connection, level::types::java_hash, opcodes::Opcode};
use super::datagram::frame;

fn string(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend((value.encode_utf16().count() as u16).to_be_bytes());
    bytes.extend(value.encode_utf16().flat_map(u16::to_be_bytes));
}

pub(super) fn connect(auth: u64, password: &str) -> Vec<u8> {
    let mut body = auth.to_be_bytes().to_vec();
    body.extend(0i32.to_be_bytes()); // No gameplay mods in the vanilla registry.
    body.extend(java_hash(password).to_be_bytes());
    string(&mut body, "1.4.1");
    body.push(0); // No nearby crafting or quest tracking preferences.
    body.extend(5u32.to_be_bytes());
    body.extend([255, 0, 0, 0, 0]); // No slot yet, no installed DLC reported.
    frame(Opcode::CONNECT_REQUEST, &body)
}

pub(super) fn appearance(slot: u8, config: &Connection) -> Vec<u8> {
    let mut body = vec![slot];
    body.extend(rand::random_range(1..i32::MAX).to_be_bytes());
    // HumanLook without custom clothing colors. Six zero-based appearance
    // indices follow the flag byte (hair, face, hair color, skin, eyes, iris).
    body.extend([0; 7]);
    string(&mut body, &config.name);
    frame(Opcode::PLAYER_APPEARANCE, &body)
}

pub(super) fn select(character: i32) -> Vec<u8> {
    let mut body = character.to_be_bytes().to_vec();
    // Select the existing server character, never upload a local save.
    body.push(0);
    frame(Opcode::SELECTED_CHARACTER, &body)
}

pub(super) fn spawn(slot: u8, level: &str, island: Option<[i32; 3]>) -> Vec<u8> {
    // PacketSpawnPlayer confirms the server-assigned location. The second
    // bit (server-supplied invincibility duration) is always zero here.
    let mut body = vec![slot, u8::from(island.is_some())];
    if let Some(coords) = island {
        body.extend(coords.into_iter().flat_map(i32::to_be_bytes));
    } else {
        string(&mut body, level);
    }
    frame(Opcode::SPAWN_PLAYER, &body)
}

pub(super) fn region(op: u16, level: i32, (x, y): (i32, i32)) -> Vec<u8> {
    let mut body = level.to_be_bytes().to_vec();
    body.extend(x.to_be_bytes());
    body.extend(y.to_be_bytes());
    frame(op, &body)
}
