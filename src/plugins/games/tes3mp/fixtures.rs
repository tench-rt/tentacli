//! Small TES3MP 0.8.1 server messages assembled from protocol fields.

use super::{opcodes::Opcode as Op, wire::Writer};

pub(super) fn message(op: u8, guid: u64, fields: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut w = Writer::default();
    w.push(op.into(), 8);
    w.push(guid, 64);
    fields(&mut w);
    w.bytes
}

pub(crate) fn player(guid: u64, name: &str) -> Vec<u8> {
    message(Op::ID_PLAYER_BASEINFO, guid, |w| {
        for s in [name, "", "Dark Elf", "dark_elf_hair", "dark_elf_head"] {
            w.string(s);
        }
        w.push(8, 8); // ESM NPC flags. The birthsign immediately follows.
        w.string("The Mage");
        w.push(0, 1);
    })
}

pub(super) fn pose(w: &mut Writer, x: f32) {
    let mut body = [0; 24];
    // XYZ then rotation, with the whole aggregate reversed by CrabNet.
    body[20..].copy_from_slice(&x.to_be_bytes());
    w.compressed(&body);
}

pub(crate) fn movement(guid: u64, x: f32) -> Vec<u8> {
    message(Op::ID_PLAYER_POSITION, guid, |w| {
        pose(w, x);
        pose(w, 0.0);
    })
}

pub(super) fn cell(w: &mut Writer, name: &str) {
    // Interior flag and unused grid (0,0).
    let mut data = [0; 12];
    data[11] = 1;
    w.compressed(&data);
    w.string(name);
}

pub(crate) fn actor_list(name: &str, action: u8, actors: &[(u32, &str)]) -> Vec<u8> {
    message(Op::ID_ACTOR_LIST, 99, |w| {
        cell(w, name);
        w.push(actors.len() as u64, 32);
        w.push(action.into(), 8);
        for (reference, base) in actors {
            // Base ID uses an aligned, uncompressed RakString.
            w.push(base.len() as u64, 16);
            while w.bits % 8 != 0 {
                w.push(0, 1);
            }
            for b in base.bytes() {
                w.push(b.into(), 8);
            }
            w.push((*reference).into(), 32);
            w.push(0, 32);
        }
    })
}

pub(crate) fn actors(name: &str, updates: &[(u32, f32)], destination: Option<&str>) -> Vec<u8> {
    let op = if destination.is_some() {
        Op::ID_ACTOR_CELL_CHANGE
    } else {
        Op::ID_ACTOR_POSITION
    };
    message(op, 99, |w| {
        cell(w, name);
        w.push(updates.len() as u64, 32);
        for &(reference, x) in updates {
            w.push(reference.into(), 32);
            w.push(0, 32);
            if let Some(new_cell) = destination {
                cell(w, new_cell);
            }
            pose(w, x);
            pose(w, 0.0);
            if destination.is_some() {
                w.push(0, 1);
            } // Not a follower.
        }
    })
}

pub(crate) fn object(name: &str, op: u8, id: u32, player: u64) -> Vec<u8> {
    message(op, 99, |w| {
        w.push(5, 8); // Server script
        w.push(1, 32);
        cell(w, name);
        if op == Op::ID_OBJECT_ACTIVATE {
            w.push(0, 1);
        } // Activated target is a reference.
        w.string("chest_small_01");
        w.push(id.into(), 32);
        w.push(0, 32);
        match op {
            Op::ID_OBJECT_LOCK => w.push(25, 32),
            Op::ID_OBJECT_ACTIVATE => {
                w.push(1, 1);
                w.push(player, 64);
            }
            Op::ID_OBJECT_DELETE => {}
            _ => panic!("Unhandled object fixture"),
        }
    })
}

pub(crate) fn equipment(guid: u64, items: &[(u32, &str)]) -> Vec<u8> {
    message(Op::ID_PLAYER_EQUIPMENT, guid, |w| {
        w.push(0, 1); // Slot delta
        w.push(items.len() as u64, 32);
        for (slot, item) in items {
            w.push((*slot).into(), 32);
            w.string(item);
            w.push(u64::from(!item.is_empty()), 32);
            w.push(u32::MAX.into(), 32);
            w.push((-1f32).to_bits().into(), 32);
        }
    })
}
