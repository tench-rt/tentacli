//! Vanilla 1.4.1 messages assembled from independent big-endian fields.
use super::{level::types::java_hash, opcodes::Opcode as Op};

pub(super) fn string(v: &mut Vec<u8>, name: &str) {
    v.extend((name.encode_utf16().count() as u16).to_be_bytes());
    v.extend(name.encode_utf16().flat_map(u16::to_be_bytes));
}

pub(super) fn content(v: &mut Vec<u8>, body: &[u8]) {
    v.extend((body.len() as u32).to_be_bytes());
    v.extend_from_slice(body);
}

pub(crate) fn movement(slot: u8, x: f32) -> Vec<u8> {
    let mut v = Op::PLAYER_MOVEMENT.to_be_bytes().to_vec();
    v.extend(java_hash("surface").to_be_bytes());
    // Spawned, moving normally. No object use. The teleport counter is 0.
    v.extend([slot, 1, 0]);
    for f in [x, 64., 1., 0.] {
        v.extend(f.to_be_bytes());
    }
    v.extend([0, 0]); // hotbar slot and equipment set
    v.extend([0; 8]); // no input vector
    v.push(0); // continuation of the interleaved movement flags
    v
}

pub(crate) fn appearance(slot: u8, name: &str) -> Vec<u8> {
    let mut v = Op::PLAYER_APPEARANCE.to_be_bytes().to_vec();
    v.push(slot);
    v.extend(42i32.to_be_bytes());
    v.extend([0; 7]); // default indices, no custom clothing colors
    string(&mut v, name);
    v
}

pub(crate) fn disconnect(slot: u8) -> Vec<u8> {
    let mut v = Op::DISCONNECT.to_be_bytes().to_vec();
    v.extend([slot, 13]); // client closed the connection
    content(&mut v, &[]);
    v
}

pub(crate) fn mob(uid: i32) -> Vec<u8> {
    let mut v = Op::SPAWN_MOB.to_be_bytes().to_vec();
    v.extend(java_hash("surface").to_be_bytes());
    v.extend(3u16.to_be_bytes()); // cow
    let mut spawn = Vec::new();
    for n in [uid, 50, 45, 0] {
        spawn.extend(n.to_be_bytes());
    }
    spawn.extend([0; 12]); // resilience and its last gain time
    spawn.push(0);
    for f in [-1f32, 32., 0., 0.] {
        spawn.extend(f.to_be_bytes());
    }
    spawn.extend((-1i16).to_be_bytes()); // no path
    spawn.extend([255; 6]); // no rope holder, empty rope stack
    spawn.extend([0; 12]); // hunger and milking timer
    spawn.extend([0; 11]); // common flag continuation, combat time and empty buffs
    spawn.extend([0; 12]); // tameness and growth timer
    content(&mut v, &spawn);
    v
}

pub(crate) fn hit(uid: i32, attacker: i32) -> Vec<u8> {
    let mut v = Op::HIT_MOB.to_be_bytes().to_vec();
    v.extend(uid.to_be_bytes());
    for f in [-1f32, 32., 0., 0.] {
        v.extend(f.to_be_bytes());
    }
    v.extend(45i32.to_be_bytes()); // health before the hit
    let mut hit = vec![0];
    hit.extend(11i32.to_be_bytes());
    hit.extend([0; 12]); // no knockback
    hit.extend([3, 0, 0]); // critical, damage tip, empty GND map
    content(&mut v, &hit);
    v.extend(attacker.to_be_bytes());
    v
}

pub(super) fn approved(slot: u8) -> Vec<u8> {
    let mut v = Op::CONNECT_APPROVED.to_be_bytes().to_vec();
    v.extend([0; 8]); // private session echo has already been removed
    v.extend([slot, 4]);
    v.extend(42i64.to_be_bytes());
    v.extend([0, 0]); // returning character, user permission
    content(&mut v, &[0]);
    content(&mut v, &[0; 25]);
    v
}

pub(super) fn level(name: &str, width: i32, height: i32) -> Vec<u8> {
    let mut v = Op::LEVEL_DATA.to_be_bytes().to_vec();
    v.extend([0; 3]); // level type and non-island flag
    string(&mut v, name);
    v.extend(width.to_be_bytes());
    v.extend(height.to_be_bytes());
    v.extend([0; 2]); // no recent deaths
    content(&mut v, &[0; 5]);
    v.extend([0; 2]); // regions will arrive separately
    v
}

pub(super) fn change_level(slot: u8, name: &str) -> Vec<u8> {
    let mut v = Op::PLAYER_LEVEL_CHANGE.to_be_bytes().to_vec();
    v.extend([slot, 0]);
    string(&mut v, name);
    v
}

pub(super) fn at(op: u16, name: &str, x: i32, y: i32) -> Vec<u8> {
    let mut v = op.to_be_bytes().to_vec();
    v.extend(java_hash(name).to_be_bytes());
    v.extend(x.to_be_bytes());
    v.extend(y.to_be_bytes());
    v
}

pub(super) fn edge_region(tree: bool) -> Vec<u8> {
    // On a 17×17 map region (1,1) has one cell, (16,16).
    let mut v = at(Op::REGION_DATA, "room", 1, 1);
    let mut data = vec![0, 0, 0, 3]; // biome, grass tile
    if tree {
        // Bit 0 is the tile placement flag, bit 1 the occupied base,
        // bit 2 the object placement flag. Other layers and wire are empty.
        data.extend([2, 0, 2, 1]); // oak, rotation 1
    } else {
        data.push(0);
    }
    data.push(0); // wire
    if tree {
        data.push(0);
    } // ninth flag starts a new byte
    data.extend((-1i32).to_be_bytes());
    content(&mut v, &data);
    v
}

pub(super) fn drop_coins(uid: i32, amount: i32) -> Vec<u8> {
    let mut v = Op::SPAWN_PICKUP_ENTITY.to_be_bytes().to_vec();
    v.extend(java_hash("surface").to_be_bytes());
    v.extend(0u16.to_be_bytes()); // item pickup
    let mut spawn = uid.to_be_bytes().to_vec();
    spawn.extend([0; 16]); // position
    spawn.extend([0; 8]); // reservation
    spawn.extend(120_638i64.to_be_bytes());
    spawn.extend(500i32.to_be_bytes());
    spawn.extend([0; 4]);
    spawn.push(0); // no target
    spawn.extend([0; 8]); // height and velocity
    spawn.push(1); // from a death
    spawn.extend([0; 8]); // private owner
    spawn.extend([0, 1, 0, 3]); // main inventory slot 3
    content(&mut spawn, &coins(amount));
    content(&mut v, &spawn);
    v
}

pub(super) fn coins(amount: i32) -> Vec<u8> {
    let mut stack = 108i16.to_be_bytes().to_vec();
    stack.extend(amount.to_be_bytes());
    stack.push(0); // unlocked
    content(&mut stack, &[0; 2]); // empty GND map
    stack
}

pub(super) fn arrow(uid: i32) -> Vec<u8> {
    let mut v = Op::SPAWN_PROJECTILE.to_be_bytes().to_vec();
    v.extend(java_hash("surface").to_be_bytes());
    v.extend(29u16.to_be_bytes()); // zombie arrow
    let mut spawn = uid.to_be_bytes().to_vec();
    spawn.extend([0; 2]); // no modifiers
    for f in [0f32, 32., 1., 0., 0., 60.] {
        spawn.extend(f.to_be_bytes());
    }
    spawn.extend(480i32.to_be_bytes()); // pixels, two seconds at 60 px/250 ms
    spawn.extend(25i16.to_be_bytes());
    spawn.extend(4123i32.to_be_bytes());
    spawn.extend([0; 14]); // base damage profile
    spawn.extend([0; 8]); // no previous hits, cooldowns or objects
    content(&mut v, &spawn);
    v
}

pub(super) fn clock(time: i64) -> Vec<u8> {
    let mut v = Op::WORLD_DATA.to_be_bytes().to_vec();
    v.extend(time.to_be_bytes());
    v.extend([0; 9]); // day/night clock and sleeping flag
    v
}

pub(super) fn settler(uid: i32, owner: i64) -> Vec<u8> {
    let mut v = Op::SPAWN_MOB.to_be_bytes().to_vec();
    v.extend(java_hash("surface").to_be_bytes());
    v.extend(63u16.to_be_bytes()); // elderhuman
    let mut spawn = Vec::new();
    for n in [uid, 150, 123, 0] {
        spawn.extend(n.to_be_bytes());
    }
    spawn.extend([0; 12]); // resilience
    spawn.push(3); // direction, no rider, object use, mission or strike
    spawn.extend([0; 16]); // position
    spawn.extend((-1i16).to_be_bytes());
    spawn.extend(10i32.to_be_bytes()); // quality of life
    spawn.extend(30i32.to_be_bytes()); // happiness
    spawn.extend(0.5f32.to_be_bytes());
    spawn.extend(1f32.to_be_bytes());
    spawn.extend([0; 9]); // flags, last combat
    spawn.push(10); // equipment management and hide on low health
    spawn.extend((-1i32).to_be_bytes()); // no adventure party
    spawn.extend(4i32.to_be_bytes()); // team
    spawn.extend(owner.to_be_bytes());
    spawn.extend(owner.to_be_bytes()); // following a quest player
    spawn.extend([0; 2]); // no buffs
    spawn.extend([0; 10]); // visitor settlement, seed, no traits
    spawn.push(2); // default appearance, named
    string(&mut spawn, "Finn");
    spawn.extend(1f32.to_be_bytes()); // hunger
    spawn.extend([0; 4]); // no work items or equipment
    content(&mut v, &spawn);
    v
}
