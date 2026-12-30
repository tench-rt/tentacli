use super::super::decode::Decoder;
use crate::client::prelude::*;
use anyhow::Result;
use binrw::BinRead;
use serde::Serialize;

// World coordinates are pixels (32 per tile), +X right and +Y down.
// Mob movement integrates dx and dy in pixels per 250 ms of game time.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(in super::super) struct Position {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

pub(super) fn movement(d: &mut Decoder<'_>) -> Result<i16> {
    d.bits("direction", 2)?;
    d.record::<Position>("position")?;
    if d.flag("has_rider")? {
        d.i32("rider_uid")?;
    }
    if d.flag("has_mount")? {
        d.i32("mount_uid")?;
    }
    d.flag("stop_on_arrival")?;
    // -1 ends the common movement record. Other IDs introduce a path
    // specific to a MobMovement subclass with no separate length.
    let id = d.i16("movement_id")?;
    if (0..=11).contains(&id) {
        d.group("path", |d| path(d, id))?;
    }
    Ok(id)
}

pub(super) fn resilience(d: &mut Decoder<'_>) -> Result<()> {
    d.f32("resilience")?;
    d.i64("last_resilience_ms")?;
    Ok(())
}

// PlayerGeneral carries a PlayerMob without a registry ID. SpawnMob
// provides the ID outside the length-delimited spawn payload.
pub(in super::super) fn spawn(d: &mut Decoder<'_>, kind: Option<u16>) -> Result<()> {
    d.i32("mob_uid")?;
    d.i32("max_health")?;
    d.i32("health")?;
    if kind.is_none() {
        d.flag("dead")?;
    }
    d.i32("max_resilience")?;
    resilience(d)?;
    let movement = movement(d)?;
    if !(-1..=11).contains(&movement) {
        return Ok(());
    }
    if kind.is_none() {
        super::super::player::types::motion(d)?;
    }
    let species = kind.and_then(|id| super::super::catalog::MOB.get(usize::from(id)).copied());
    if let Some(name) = species
        && !super::species::motion(d, name)?
    {
        return Ok(());
    }
    if d.left() > 0 && (kind.is_none() || species.is_some()) {
        d.extension(|d| details(d, species));
    }
    Ok(())
}

fn details(d: &mut Decoder<'_>, species: Option<&str>) -> Result<()> {
    if d.flag("uses_mana")? {
        d.i32("max_mana")?;
        d.f32("mana")?;
        d.i64("last_spent_ms")?;
        d.flag("exhausted")?;
    }
    if d.flag("following")? {
        d.i32("following_uid")?;
    }
    d.flag("mount_sets_position")?;
    d.i64("last_combat_ms")?;
    // Mob.setupSpawnPacket sends mana recovery a second time after
    // lastCombatTime. It shares the main flag stream.
    if d.flag("mana_recovery")? {
        d.i64("mana_spent_ms")?;
        d.flag("mana_exhausted")?;
    }
    d.flag("secondary_incursion_boss")?;
    if let Some(name) = species
        && super::species::human(name)
    {
        super::species::fields(d)?;
    }
    d.group("effects", super::super::effect::types::all)?;
    if species.is_none_or(super::species::human) {
        attack(d)?;
    }
    if let Some(name) = species {
        super::species::spawn(d, name)
    } else {
        super::super::player::types::spawn_details(d)
    }
}

fn attack(d: &mut Decoder<'_>) -> Result<()> {
    // ItemAttackerMob and ServerFollowersManager share the flags of
    // the base Mob. The attack carries an inline copy of the held item.
    if d.flag("attacking")? {
        d.group("weapon", super::super::inventory::types::stack)?;
        d.f32("attack_dir_x")?;
        d.f32("attack_dir_y")?;
        d.i64("attack_ms")?;
        d.u16("attack_seed")?;
    }
    if d.flag("summon_focus")? {
        d.i32("focus_uid")?;
    }
    Ok(())
}

// Registry order is local to MobMovement. Relative paths target an
// entity UID. Absolute centers, offsets, radii and distances use pixels.
fn path(d: &mut Decoder<'_>, id: i16) -> Result<()> {
    let labels = [
        "constant",
        "levelpos",
        "relative",
        "circlerelative",
        "circlelevel",
        "spiralrelative",
        "spirallevel",
        "diagonallinefixed",
        "lcirclerelative",
        "lcirclelevel",
        "whiprelative",
        "charge",
    ];
    d.set("kind", labels[id as usize]);
    match id {
        0 => {
            d.f32("move_x")?;
            d.f32("move_y")?;
        }
        1 => {
            d.f32("x")?;
            d.f32("y")?;
        }
        2 | 3 | 8 | 10 => {
            d.i32("target_uid")?;
            d.f32("offset_x")?;
            d.f32("offset_y")?;
        }
        4 | 6 | 9 => {
            d.f32("center_x")?;
            d.f32("center_y")?;
        }
        5 | 7 | 11 => {
            d.i32("target_uid")?;
        }
        _ => {}
    }
    match id {
        2 => {
            d.flag("imitate_direction")?;
            d.flag("stop_on_collision")?;
        }
        3 | 4 => {
            d.i32("radius")?;
            d.f32("speed")?;
            d.f32("angle_offset")?;
            d.flag("reversed")?;
        }
        5 | 6 => {
            d.i64("started_ms")?;
            d.f32("radius")?;
            d.i32("half_turns")?;
            d.f32("radius_decrease")?;
            d.f32("speed")?;
            d.f32("start_angle")?;
            d.flag("clockwise")?;
            d.flag("mark_arrived")?;
        }
        7 => {
            d.f32("center_x")?;
            d.f32("center_y")?;
            d.f32("distance")?;
            d.f32("angle")?;
        }
        8 | 9 => {
            d.i64("started_ms")?;
            d.i32("start_offset_ms")?;
            d.f32("radius")?;
            d.f32("end_radius_offset")?;
            d.f32("start_angle")?;
            d.f32("end_angle_offset")?;
        }
        10 => {
            // PacketWriter.putNextEnum counts the bits in the enum
            // length itself, so four modes take three bits.
            d.bits("mode", 3)?;
            d.i64("started_ms")?;
            d.i32("duration_ms")?;
            d.f32("delta_x")?;
            d.f32("delta_y")?;
        }
        11 => {
            d.f32("distance_offset")?;
            d.flag("stop_on_collision")?;
        }
        _ => {}
    }
    Ok(())
}
