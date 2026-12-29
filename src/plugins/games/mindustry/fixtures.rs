use super::opcodes::Opcode;

pub(crate) fn frame(id: u8, body: &[u8]) -> Vec<u8> {
    let len = body.len() as u16;
    let mut wire = (len + 4).to_be_bytes().to_vec();
    wire.push(id);
    wire.extend(len.to_be_bytes());
    wire.push(0); // Plain TCP frame.
    wire.extend(body);
    wire
}

pub(crate) fn player(id: u32, name: Option<&str>, x: f32) -> Vec<u8> {
    let mut data = id.to_be_bytes().to_vec();
    data.push(12); // EntityMapping.Player
    data.extend(player_state(name, x, None, false));
    data
}

fn player_state(name: Option<&str>, x: f32, unit: Option<u32>, saved: bool) -> Vec<u8> {
    let mut data = vec![];
    data.extend([0, 0]); // Admin and boost.
    data.extend(0x66ccffffu32.to_be_bytes());
    if saved {
        data.push(0); // Player.write also stores the last command
    }
    data.extend(12f32.to_be_bytes());
    data.extend(14f32.to_be_bytes());
    data.push(u8::from(name.is_some()));
    if let Some(name) = name {
        let bytes = cesu8::to_java_cesu8(name);
        data.extend((bytes.len() as u16).to_be_bytes());
        data.extend(bytes.as_ref());
    }
    data.extend((-1i16).to_be_bytes()); // No selected block.
    data.extend(0i32.to_be_bytes());
    data.extend([0, 1, 0]); // Idle, team 1, chat closed.
    data.push(if unit.is_some() { 2 } else { 0 });
    data.extend(unit.unwrap_or_default().to_be_bytes());
    data.extend(x.to_be_bytes());
    data.extend(24f32.to_be_bytes());
    data
}

pub(crate) fn entities(rows: &[Vec<u8>]) -> Vec<u8> {
    let data = rows.concat();
    let mut body = (rows.len() as u16).to_be_bytes().to_vec();
    body.extend((data.len() as u16).to_be_bytes());
    body.extend(data);
    frame(Opcode::ENTITY_SNAPSHOT, &body)
}

pub(crate) fn building(tile: u32, block: u16) -> Vec<u8> {
    let mut body = tile.to_be_bytes().to_vec();
    body.extend(block.to_be_bytes());
    body.push(1);
    body.extend(0i32.to_be_bytes());
    frame(Opcode::SET_TILE, &body)
}

pub(crate) fn unit_data(saved: bool, payload: Option<Vec<u8>>) -> Vec<u8> {
    let payloads = payload.map(|unit| {
        let mut bytes = vec![1, 0, 3]; // Present, unit payload, UnitEntity
        bytes.extend(unit);
        vec![bytes]
    });
    unit_state(saved, payloads, None, u32::MAX, 0, 12)
}

pub(crate) fn carrier(id: u32, payloads: Vec<Vec<u8>>) -> Vec<u8> {
    let mut row = id.to_be_bytes().to_vec();
    row.push(5); // PayloadUnit
    row.extend(unit_state(false, Some(payloads), None, u32::MAX, 0, 0));
    entities(&[row])
}

pub(crate) fn building_payload(block: u16) -> Vec<u8> {
    let mut bytes = vec![1, 1]; // Present, BuildPayload
    bytes.extend(block.to_be_bytes());
    bytes.push(1); // Building save revision
    bytes.extend(80f32.to_be_bytes());
    bytes.extend([0x83, 1, 3, 1, 9]); // Rotation 3, team, version, enabled, items
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes()); // Lead
    bytes.extend(4i32.to_be_bytes());
    bytes.extend([255, 255]); // Efficiencies
    bytes
}

pub(crate) fn drop_payload(id: u32, x: f32, y: f32) -> Vec<u8> {
    let mut bytes = vec![2]; // TypeIO unit reference
    bytes.extend(id.to_be_bytes());
    bytes.extend(x.to_be_bytes());
    bytes.extend(y.to_be_bytes());
    frame(Opcode::PAYLOAD_DROPPED, &bytes)
}

fn unit_state(
    saved: bool,
    payloads: Option<Vec<Vec<u8>>>,
    host: Option<u32>,
    target: u32,
    item: i16,
    amount: i32,
) -> Vec<u8> {
    let mut bytes = vec![];
    if saved {
        bytes.extend(9u16.to_be_bytes());
    } // UnitEntity.write revision
    bytes.push(0); // No abilities
    if !saved {
        bytes.extend(32f32.to_be_bytes());
        bytes.extend(48f32.to_be_bytes());
    }
    if let Some(id) = host {
        bytes.push(0); // TypeIO.writeController, player
        bytes.extend(id.to_be_bytes());
    } else {
        bytes.push(2); // Default AI controller
    }
    bytes.extend(1f32.to_be_bytes()); // Elevation
    bytes.extend(0f64.to_be_bytes()); // Logic flag
    bytes.extend(90f32.to_be_bytes());
    bytes.push(0); // Not firing
    bytes.extend(target.to_be_bytes()); // Point2.pack or -1
    bytes.push(0); // No mounts
    if let Some(payloads) = payloads {
        bytes.extend((payloads.len() as u32).to_be_bytes());
        for payload in payloads {
            bytes.extend(payload);
        }
    }
    bytes.extend(0i32.to_be_bytes()); // Build queue
    bytes.extend(90f32.to_be_bytes()); // Rotation
    bytes.extend(10f32.to_be_bytes()); // Shield
    bytes.push(0); // Not a core unit
    bytes.extend(item.to_be_bytes());
    bytes.extend(amount.to_be_bytes());
    bytes.extend(0u32.to_be_bytes()); // No statuses
    bytes.push(1); // Sharded
    bytes.extend(1u16.to_be_bytes()); // Unit type
    bytes.push(0); // No build update
    for v in [2f32, 4., 64., 80.] {
        bytes.extend(v.to_be_bytes());
    } // Velocity and position
    bytes
}

// The saved player is the host (ID 0). Its alpha delivers directly to the core,
// so the cargo ID can stay at the default copper even while mining lead.
pub(crate) fn mining_world() -> Vec<u8> {
    let mut body = 2u32.to_be_bytes().to_vec(); // Data patch version
    body.extend(0u32.to_be_bytes()); // No data patches
    body.extend([0; 6]); // Empty rules, locales and map tags
    body.extend(1i32.to_be_bytes()); // Wave
    body.extend(0f32.to_be_bytes()); // Wave time
    body.extend(0f64.to_be_bytes()); // Tick
    body.extend([0; 16]); // Random state
    body.extend(0i32.to_be_bytes()); // Host player
    body.extend(2u16.to_be_bytes()); // Player revision
    body.extend(player_state(Some("Nova"), 8., Some(679), true));
    let tables: &[(u8, &[&str])] = &[
        (0, &["copper", "lead", "sand", "graphite", "thorium"]),
        (
            1,
            &[
                "air",
                "stone",
                "ore-copper",
                "ore-lead",
                "sand-floor",
                "graphitic-wall",
                "ore-crystal-thorium",
                "core-shard",
                "conveyor",
                "conduit",
                "router",
                "vault",
            ],
        ),
        (4, &["water", "oil"]),
        (6, &["dagger", "alpha"]),
    ];
    body.push(tables.len() as u8);
    for &(kind, names) in tables {
        body.push(kind);
        body.extend((names.len() as u16).to_be_bytes());
        for name in names {
            body.extend((name.len() as u16).to_be_bytes());
            body.extend(name.as_bytes());
        }
    }
    body.extend(3u16.to_be_bytes()); // Width
    body.extend(2u16.to_be_bytes()); // Height
    // The lead run covers (2, 0) and (0, 1). The next two cells are sand.
    for (floor, overlay) in [(1u16, 2u16), (1, 3), (4, 0)] {
        body.extend(floor.to_be_bytes());
        body.extend(overlay.to_be_bytes());
        body.push(1); // One additional cell
    }
    body.extend(0u16.to_be_bytes()); // Air
    body.extend([0, 5]); // No building data, six tiles
    frame(Opcode::WORLD_STREAM, &body)
}

pub(crate) fn miner(target: u32, item: i16, amount: i32) -> Vec<u8> {
    let mut unit = 679u32.to_be_bytes().to_vec();
    unit.push(3); // UnitEntity
    unit.extend(unit_state(false, None, Some(0), target, item, amount));
    entities(&[unit])
}

pub(crate) fn stockpile(stacks: &[(u16, i32)]) -> Vec<u8> {
    let mut body = 60f32.to_be_bytes().to_vec(); // Wave time
    body.extend(1i32.to_be_bytes()); // Wave
    body.extend(0i32.to_be_bytes()); // Enemies
    body.extend([0, 0]); // Running, game not over
    body.extend(4i32.to_be_bytes()); // Universe seconds
    body.push(60); // TPS
    body.extend([0; 16]); // Random state
    body.extend((4 + stacks.len() as u16 * 6).to_be_bytes());
    body.extend([1, 1]); // One team, Sharded
    body.extend((stacks.len() as u16).to_be_bytes());
    for (item, amount) in stacks {
        body.extend(item.to_be_bytes());
        body.extend(amount.to_be_bytes());
    }
    frame(Opcode::STATE_SNAPSHOT, &body)
}

const TRANSPORT: [(u32, u16); 4] = [(0, 8), (1 << 16, 9), (2 << 16, 10), (1, 11)];

pub(crate) fn transport_tiles() -> [Vec<u8>; 4] {
    TRANSPORT.map(|(tile, block)| building(tile, block))
}

pub(crate) fn logistics(belt: &[u16], liquid: Option<(u16, f32)>) -> Vec<u8> {
    let mut records = vec![];
    // Place a conveyor, a conduit, a router and a vault in the same snapshot. A
    // missing or extra subclass byte breaks every building after the first one.
    for (tile, block) in TRANSPORT {
        records.extend(tile.to_be_bytes());
        records.extend(block.to_be_bytes());
        records.extend(100f32.to_be_bytes());
        records.extend([0x80, 1, 3, 1]); // Rotation, team, base revision, enabled
        if block == 9 {
            records.push(12); // Liquid module and legacy consume bit
            records.extend(u16::from(liquid.is_some()).to_be_bytes());
            if let Some((id, volume)) = liquid {
                records.extend(id.to_be_bytes());
                records.extend(volume.to_be_bytes());
            }
        } else {
            records.push(9); // Item module and legacy consume bit
            let stacks = match block {
                8 => {
                    let mut totals = std::collections::BTreeMap::new();
                    for &id in belt {
                        *totals.entry(id).or_insert(0i32) += 1;
                    }
                    totals.into_iter().collect::<Vec<_>>()
                }
                10 => vec![(1, 1)], // Router holding one lead
                _ => vec![(0, 40), (1, 80)],
            };
            records.extend((stacks.len() as u16).to_be_bytes());
            for (item, amount) in stacks {
                records.extend(item.to_be_bytes());
                records.extend(amount.to_be_bytes());
            }
        }
        records.extend([255, 255]); // Efficiencies
        if block == 8 {
            records.extend((belt.len() as u32).to_be_bytes());
            for (slot, &id) in belt.iter().enumerate() {
                records.extend(id.to_be_bytes());
                records.extend([0, (slot * 80) as u8]); // Centered laterally, spaced along belt
            }
        }
    }
    let mut data = 4u16.to_be_bytes().to_vec();
    data.extend((records.len() as u16).to_be_bytes());
    data.extend(records);
    frame(Opcode::BLOCK_SNAPSHOT, &data)
}
