//! Small, deterministic frames in the order written by WWServer.

use super::opcodes::{Call, Create, Method, Opcode};

pub(crate) fn frame(op: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = ((body.len() + 1) as u32).to_le_bytes().to_vec();
    bytes.push(op);
    bytes.extend(body);
    bytes
}

pub(super) fn text(bytes: &mut Vec<u8>, s: &str) {
    // All fixture strings fit in the first .NET length group.
    assert!(s.len() < 128);
    bytes.push(s.len() as u8);
    bytes.extend(s.as_bytes());
}

pub(super) fn profile(bytes: &mut Vec<u8>, id: i32, name: &str, spectator: bool) {
    bytes.extend(id.to_le_bytes());
    text(bytes, name);
    player_data(bytes, spectator);
}

fn player_data(bytes: &mut Vec<u8>, spectator: bool) {
    bytes.push(14); // Tagged Version node with one boolean child.
    text(bytes, "Version");
    bytes.push(4);
    bytes.extend(1706170i32.to_le_bytes());
    bytes.push(1);
    text(bytes, "observer");
    bytes.extend([1, u8::from(spectator), 0]);
}

pub(crate) fn player(id: i32, name: &str) -> Vec<u8> {
    let mut body = Vec::new();
    profile(&mut body, id, name, false);
    frame(Opcode::RESPONSE_PLAYER_JOINED, &body)
}

pub(crate) fn spectator(id: i32, enabled: bool) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    player_data(&mut body, enabled);
    frame(Opcode::SYNC_PLAYER_DATA, &body)
}

pub(crate) fn roster(zone: i32) -> Vec<u8> {
    let mut body = zone.to_le_bytes().to_vec();
    body.extend(0i16.to_le_bytes());
    frame(Opcode::RESPONSE_JOINING_CHANNEL, &body)
}

pub(super) fn creation(uid: u32, creator: i32, prefab: &str, call: u16, count: u8) -> Vec<u8> {
    let mut body = creator.to_le_bytes().to_vec();
    body.extend(u16::MAX.to_le_bytes());
    body.extend(uid.to_le_bytes());
    text(&mut body, prefab);
    body.extend([call as u8, count]);
    body
}

fn vector(body: &mut Vec<u8>, x: f32, y: f32, z: f32) {
    body.push(9); // Unity Vector3, one tag for all three coordinates.
    for value in [x, y, z] {
        body.extend(value.to_le_bytes());
    }
}

fn float(body: &mut Vec<u8>, v: f32) {
    body.push(6);
    body.extend(v.to_le_bytes());
}

pub(crate) fn ship(uid: u32, owner: i32) -> Vec<u8> {
    let mut body = creation(uid, owner, "Ships/Sloop", Create::PLAYER_SHIP, 3);
    vector(&mut body, 8., 0., 24.);
    float(&mut body, 90.);
    body.push(4);
    body.extend(2i32.to_le_bytes());
    frame(Opcode::RESPONSE_CREATE, &body)
}

pub(crate) fn town(uid: u32, name: &str) -> Vec<u8> {
    let mut body = creation(uid, 1, "Towns/Nordic", Create::TOWN, 8);
    vector(&mut body, -9., 0., 18.);
    float(&mut body, 270.);
    body.extend([109, 0]); // No building plots in this example.
    body.push(4);
    body.extend(1i32.to_le_bytes());
    body.push(7);
    text(&mut body, name);
    body.extend([107, 1]); // One untagged string in a typed resource array.
    text(&mut body, "Res16");
    body.push(4);
    body.extend(3i32.to_le_bytes());
    body.push(0); // No founder.
    frame(Opcode::RESPONSE_CREATE, &body)
}

pub(super) fn remote(uid: u32, method: &str, count: u8) -> Vec<u8> {
    let mut body = (uid << 8).to_le_bytes().to_vec();
    text(&mut body, method);
    body.push(count);
    body
}

pub(crate) fn avatar(uid: u32, owner: i32) -> Vec<u8> {
    frame(
        Opcode::RESPONSE_CREATE,
        &creation(uid, owner, "Prefabs/Player", Create::PREFAB, 0),
    )
}

pub(crate) fn ready(uid: u32, waiting: bool) -> Vec<u8> {
    // The host sees the saved flag on this specific avatar, not the ship.
    let mut body = remote(uid, Method::READY_TO_RESPAWN, 2);
    body.extend([1, u8::from(waiting), 7]);
    text(&mut body, "??");
    frame(Opcode::FORWARD_TO_OTHERS_SAVED, &body)
}

pub(crate) fn respawn(sender: i32, avatar: u32, x: f32) -> Vec<u8> {
    // Directed calls carry the sender ID after forwarding by WWServer.
    let mut body = sender.to_le_bytes().to_vec();
    body.extend(remote(avatar, Method::RESPAWN, 4));
    body.push(4);
    body.extend(81i32.to_le_bytes()); // Northport
    vector(&mut body, x, 0., -24.25);
    float(&mut body, 72.5);
    body.extend([1, 1]); // Reset the saved spawn point.
    frame(Opcode::FORWARD_TO_PLAYER, &body)
}

pub(crate) fn rename(uid: u32, name: &str) -> Vec<u8> {
    let mut body = remote(uid, Method::RENAME, 1);
    body.push(7);
    text(&mut body, name);
    frame(Opcode::FORWARD_TO_ALL_SAVED, &body)
}

pub(crate) fn ownership(uid: u32, faction: i32) -> Vec<u8> {
    let mut body = remote(uid, Method::FACTION, 1);
    body.push(4);
    body.extend(faction.to_le_bytes());
    frame(Opcode::FORWARD_TO_ALL_SAVED, &body)
}

pub(crate) fn damage(target: u32, attacker: u32) -> Vec<u8> {
    // Request a loss of one eighth of primary health. The source is
    // the attacking TNObject's UID, independent of the owning player.
    let mut body = ((target << 8) | u32::from(Call::ADJUST_HP))
        .to_le_bytes()
        .to_vec();
    body.push(4);
    float(&mut body, -0.125);
    float(&mut body, 0.);
    body.push(5);
    body.extend(attacker.to_le_bytes());
    float(&mut body, 1.);
    frame(Opcode::FORWARD_TO_ALL, &body)
}

pub(crate) fn health(uid: u32, remaining: f32) -> Vec<u8> {
    let mut body = ((uid << 8) | u32::from(Call::HEALTH))
        .to_le_bytes()
        .to_vec();
    body.push(2);
    float(&mut body, remaining);
    float(&mut body, 1.);
    frame(Opcode::FORWARD_TO_OTHERS_SAVED, &body)
}

pub(crate) fn movement(uid: u32, x: f32, live: bool) -> Vec<u8> {
    // The TCP server adds a player ID to live deliveries. On re-entry it
    // emits the saved form starting directly with the packed UID.
    let mut body = Vec::new();
    if live {
        body.extend(5i32.to_le_bytes());
    }
    body.extend(((uid << 8) | u32::from(Call::SHIP_MOVE)).to_le_bytes());
    body.push(5);
    float(&mut body, x);
    float(&mut body, 24.);
    float(&mut body, 180.);
    vector(&mut body, 0., 0., -2.);
    body.extend([1, 0]); // Brake released.
    frame(
        if live {
            Opcode::FORWARD_TO_PLAYER
        } else {
            Opcode::FORWARD_TO_OTHERS_SAVED
        },
        &body,
    )
}

pub(crate) fn destroy(ids: &[u32]) -> Vec<u8> {
    let mut body = (ids.len() as u16).to_le_bytes().to_vec();
    for uid in ids {
        body.extend(uid.to_le_bytes());
    }
    frame(Opcode::RESPONSE_DESTROY, &body)
}
