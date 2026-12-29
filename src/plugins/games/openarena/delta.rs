use anyhow::{Result, ensure};
use serde_json::{Value, json};

use super::decode::Decoder;
use super::labels;
use super::world::Fields;

// Net fields are ordered by the protocol, not the C struct. Zero width is
// a float, negative widths are sign-extended. Positions use Quake units.
#[rustfmt::skip]
const ENTITY: [(&str, i8); 51] = [
    // msg.c, entityStateFields. trTime anchors the trajectory at trBase (x, y, z). The
    // velocity components are trDelta, in units/second for linear motion.
    ("trajectory_time_ms", 32), ("x", 0), ("y", 0), ("velocity_x", 0), ("velocity_y", 0),
    // Orientation uses degrees. Yaw turns in the map plane, pitch looks up/down and roll
    // banks about the forward axis. These are angular trajectory base angles.
    ("z", 0), ("yaw", 0), ("velocity_z", 0), ("pitch", 0), ("event", 10), ("angles2_yaw", 0),
    // entity_type selects how to interpret references and event_parameter. For an item pickup
    // the parameter is an item index. Animation bit 7 restarts the same sequence.
    ("entity_type", 8), ("torso_animation", 8), ("event_parameter", 8), ("legs_animation", 8),
    // The supporting entity can be a mover, the world (1022) or air (1023). trajectory
    // selects how to advance from the base. flags uses the entity EF_* bits.
    ("ground_entity_id", 10), ("trajectory", 8), ("flags", 19), ("other_entity_id", 10),
    // client_id is the owner slot for players and corpses. duration_ms belongs to position.
    // The angles_* and angles2_* triples hold extra type-specific orientations.
    ("weapon", 8), ("client_id", 8), ("angles_yaw", 0), ("duration_ms", 32),
    // origin_* is an additional point separate from trBase. solid packs a collision box or a
    // brush-model marker (labels::solid).
    ("angular_trajectory", 8), ("origin_x", 0), ("origin_y", 0), ("origin_z", 0), ("solid", 24),
    // Player powerups form a bit set. For portals this word encodes a camera reference. A
    // nonzero loop_sound selects a continuous sample.
    ("powerups", 16), ("model_index", 8), ("other_entity_id_2", 10), ("loop_sound", 8),
    // origin2_* can be the far endpoint of a beam. This vector arrives in Z, X, Y order. The
    // meaning of generic and the model indices depends on entity_type.
    ("generic", 8), ("origin2_z", 0), ("origin2_x", 0), ("origin2_y", 0), ("model_index_2", 8),
    ("angles_pitch", 0), ("time_ms", 32), ("angular_time_ms", 32), ("angular_duration_ms", 32),
    // Angular trDelta is ordered pitch, yaw, roll. For linear rotation the rates are degrees
    // per second, measured from angular_time_ms.
    ("roll", 0), ("angular_velocity_x", 0), ("angular_velocity_y", 0), ("angular_velocity_z", 0),
    ("time_2_ms", 32), ("angles_roll", 0), ("angles2_pitch", 0), ("angles2_roll", 0),
    // constant_light packs red, green, blue and intensity from low byte to high byte
    // (q_shared.h). frame selects a model animation frame.
    ("constant_light", 32), ("frame", 16),
];

#[rustfmt::skip]
const PLAYER: [(&str, i8); 48] = [
    // msg.c, playerStateFields. command_time_ms is the latest input time processed. Position
    // uses map units, velocity units/second. bob_cycle tracks footstep and view bob phase.
    ("command_time_ms", 32), ("x", 0), ("y", 0), ("bob_cycle", 8), ("velocity_x", 0),
    // View angles are in degrees. Weapon and movement timers count down in milliseconds. Legs
    // and torso timers prevent lower-priority animations from interrupting.
    ("velocity_y", 0), ("yaw", 0), ("pitch", 0), ("weapon_time_ms", -16), ("z", 0),
    ("velocity_z", 0), ("legs_time_ms", 8), ("movement_time_ms", -16), ("event_sequence", 16),
    // movement_direction is a movement sector relative to facing. event_sequence selects the
    // fresh slots in the two-entry ring of events and matching parameters.
    ("torso_animation", 8), ("movement_direction", 4), ("event_0", 8), ("legs_animation", 8),
    // movement_flags carries PMF_* state such as following another player. weapon_state
    // describes the current action, while weapon is the selected weapon ID.
    ("event_1", 8), ("movement_flags", 16), ("ground_entity_id", 10), ("weapon_state", 4),
    // Player EF_* flags are separate from PMF_*. external_event originates outside the
    // predictable event ring. Add delta_* to command angles modulo 65536 per turn.
    ("flags", 16), ("external_event", 10), ("gravity", 16), ("speed", 16), ("delta_yaw", 16),
    // view_height is the signed eye offset above the player origin. A new damage_event
    // latches the hit direction and amount. Yaw and pitch here use one byte per turn.
    ("external_event_parameter", 8), ("view_height", -8), ("damage_event", 8), ("damage_yaw", 8),
    // movement_type selects the physics mode, e.g. normal, spectator or dead.
    ("damage_pitch", 8), ("damage_count", 8), ("generic", 8), ("movement_type", 8),
    ("delta_pitch", 16), ("delta_roll", 16), ("torso_time_ms", 12), ("event_parameter_0", 8),
    // client_id may point to a followed player. grapple_* is the world point to pull toward.
    // jump_pad_entity_id identifies the pad that launched the player.
    ("event_parameter_1", 8), ("client_id", 8), ("weapon", 5), ("roll", 0), ("grapple_x", 0),
    ("grapple_y", 0), ("grapple_z", 0), ("jump_pad_entity_id", 10), ("loop_sound", 16),
];

// Return the number of value bits, excluding the format selectors. An
// explicit entity zero is represented by the nonzero bit alone.
fn value(d: &mut Decoder, width: i8, is_entity: bool) -> Result<(Value, usize)> {
    if is_entity && !d.input.flag()? {
        return Ok((if width == 0 { json!(0.0) } else { 0.into() }, 1));
    }
    if width == 0 {
        let (v, bits) = if d.input.flag()? {
            (f32::from_bits(d.input.bits(32)?), 32)
        } else {
            // Small integral floats fit in a biased 13-bit integer.
            ((d.input.bits(13)? as i32 - 4096) as f32, 13)
        };
        ensure!(v.is_finite(), "Invalid OpenArena coordinate");
        return Ok((json!(v), bits));
    }
    let bits = width.unsigned_abs() as usize;
    let v = d.input.bits(bits)?;
    if width < 0 {
        return Ok(((((v << (32 - bits)) as i32) >> (32 - bits)).into(), bits));
    }
    Ok((v.into(), bits))
}

fn fields(d: &mut Decoder, table: &[(&str, i8)], is_entity: bool) -> Result<Fields> {
    // The count covers all entries through the last changed field. Each entry still has a
    // separate present bit, so a clear bit inherits the base value.
    let count = d.input.byte()? as usize;
    ensure!(
        count <= table.len(),
        "Invalid OpenArena delta field count {count}"
    );
    let mut changes = Fields::new();
    for &(key, width) in &table[..count] {
        if !d.input.flag()? {
            continue;
        }
        let (item, bits) = value(d, width, is_entity)?;
        let end = d.input.decoded.bit;
        let start = end - bits;
        // The animation index and event ID share their storage with a
        // restart bit and a rolling counter, respectively.
        let primary = match key {
            "torso_animation" | "legs_animation" => 7,
            "event" | "external_event" => 8,
            _ => bits,
        };
        d.mark(key, start..start + primary.min(bits));
        // A portal reuses powerups for its camera. The entity type can be
        // inherited, so interpret this field only after applying the delta.
        let Some(n) = item.as_u64().filter(|_| width > 0 && key != "powerups") else {
            changes.insert(key.into(), item);
            continue;
        };
        let raw = n as u32;
        // EF_PLAYER_EVENT and EF_BOUNCE share one bit. Keep it until eType is known.
        let value = if is_entity && key == "flags" {
            item
        } else {
            labels::value(key, raw)
        };
        changes.insert(key.into(), value);
        let (alias, detail, range) = match key {
            // EF_DEAD distinguishes a detached body from a live player model.
            "flags" => ("dead", (raw & 1 != 0).into(), 0..1),
            // SpectatorClientEndFrame sets PMF_FOLLOW in the copied player state.
            "movement_flags" => ("following_player", (raw & 0x1000 != 0).into(), 12..13),
            "torso_animation" => ("torso_animation_toggle", (raw & 128 != 0).into(), 7..8),
            "legs_animation" => ("legs_animation_toggle", (raw & 128 != 0).into(), 7..8),
            "event" => ("event_counter", (raw >> 8).into(), 8..10),
            "external_event" => ("external_event_counter", (raw >> 8).into(), 8..10),
            "solid" => ("solid_bounds", labels::solid(raw), 0..bits),
            _ => continue,
        };
        if range.end <= bits {
            d.mark(alias, start + range.start..start + range.end);
        }
        changes.insert(alias.into(), detail);
    }
    Ok(changes)
}

// The first bit removes this entity from the base. For a surviving entity the next bit says
// whether a changed-field list follows.
pub fn entity(d: &mut Decoder) -> Result<Option<Fields>> {
    if d.input.flag()? {
        return Ok(None);
    }
    // A baseline-only addition carries an ID and no changed fields.
    if !d.input.flag()? {
        return Ok(Some(Fields::new()));
    }
    fields(d, &ENTITY, true).map(Some)
}

pub fn player(d: &mut Decoder, baseq3: bool) -> Result<Fields> {
    let mut changes = fields(d, &PLAYER, false)?;
    if !d.input.flag()? {
        return Ok(changes);
    }
    // Each array uses a 16-bit change mask. Powerup expirations are
    // absolute server times in ms. The other arrays use signed shorts.
    for group in ["stats", "persistent", "ammo", "powerup_until_ms"] {
        if !d.input.flag()? {
            continue;
        }
        let data = d.field(group, |d| {
            // A set bit replaces just that index. An absent ammo slot, for example, retains
            // its last known count.
            let mask = d.input.bits(16)?;
            let mut items = Fields::new();
            for index in 0..16 {
                if mask & (1 << index) == 0 {
                    continue;
                }
                let key = labels::stat(group, index, baseq3);
                let value = if group == "powerup_until_ms" {
                    d.number(&key, 32)? as i32
                } else {
                    d.number(&key, 16)? as i16 as i32
                };
                items.insert(key.clone(), labels::stat_value(group, &key, value));
            }
            Ok(Value::Object(items))
        })?;
        changes.insert(group.into(), data);
    }
    Ok(changes)
}

pub fn update(state: &mut Fields, changes: &Fields) {
    for (name, value) in changes {
        if let (Some(Value::Object(current)), Value::Object(patch)) = (state.get_mut(name), value) {
            current.extend(patch.clone());
        } else {
            state.insert(name.clone(), value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Packet;
    use crate::plugins::games::openarena::huffman::Writer;

    #[test]
    fn every_delta_field_selects_its_payload_without_format_bits() -> Result<()> {
        for (table, entity) in [(ENTITY.as_slice(), true), (PLAYER.as_slice(), false)] {
            for mode in 0..=2 {
                let mut w = Writer::default();
                let mut expected = Vec::new();
                w.bits(table.len() as u32, 8);
                for &(key, width) in table {
                    w.bits(1, 1); // changed
                    if entity {
                        if mode == 0 {
                            let zero = 32 + w.decoded.bit;
                            w.bits(0, 1);
                            expected.push((key, zero..zero + 1));
                            continue;
                        }
                        w.bits(1, 1);
                    }
                    let (value, size) = if width != 0 {
                        (0xB1AF, width.unsigned_abs() as usize)
                    } else if mode == 2 {
                        w.bits(1, 1);
                        (4.25_f32.to_bits(), 32)
                    } else {
                        w.bits(0, 1);
                        (4095, 13)
                    };
                    let start = 32 + w.decoded.bit;
                    w.bits(value, size);
                    let end = 32 + w.decoded.bit;
                    let primary = match key {
                        "torso_animation" | "legs_animation" => start..end - 1,
                        "event" | "external_event" => start..end - 2,
                        _ => start..end,
                    };
                    expected.push((key, primary));
                }
                let (encoded, decoded) = w.finish();
                let mut d = Decoder::new(&encoded);
                let changes = fields(&mut d, table, entity)?;
                assert_eq!(d.input.decoded.data, decoded);
                let mut packet = Packet::default();
                packet.content.body.extend(1_u32.to_le_bytes());
                packet.content.body.extend(decoded);
                d.offsets.apply(&mut packet);
                for (key, bits) in expected {
                    assert!(changes.contains_key(key));
                    assert_eq!(packet.field_bits(key), Some(bits), "{key} in mode {mode}");
                }
                for (key, alias, range) in [
                    ("torso_animation", "torso_animation_toggle", 7..8),
                    ("legs_animation", "legs_animation_toggle", 7..8),
                    ("flags", "dead", 0..1),
                    ("movement_flags", "following_player", 12..13),
                    ("event", "event_counter", 8..10),
                    ("external_event", "external_event_counter", 8..10),
                ] {
                    let expected = packet
                        .field_bits(key)
                        .filter(|bits| bits.len() > 1 || range.end == 1)
                        .map(|bits| bits.start + range.start..bits.start + range.end);
                    assert_eq!(packet.field_bits(alias), expected, "{alias} in mode {mode}");
                }
            }
        }
        Ok(())
    }
}
