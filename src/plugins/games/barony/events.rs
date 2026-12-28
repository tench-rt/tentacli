//! Semantic descriptions for the Barony v5.0.2 Direct-IP protocol.
//!
//! The decoder passes the inner tag separately from the displayed fields.
//! Correlation is local to one connection. A sound alone cannot identify
//! the actor. SAFE retransmissions remain visible in packet logs.

mod breakables;
mod catalog;
mod correlation;
mod debris;
mod identity;
mod interactions;
mod launchers;
mod lmp;
mod maps;
mod objects;
mod placements;
mod rooms;
mod roster;
mod traps;
mod walls;

use catalog::LOCAL;

use super::frame;
use super::lobby::LOBBY_SLOTS;
use super::opcodes::Opcode;
use crate::client::prelude::*;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

// Local inference window for pairing a positional sound with an entity update.
// Barony supplies neither a shared event ID nor a time limit for the pair.
const CORRELATION: Duration = Duration::from_millis(150);
// Local limits on tracked entities and recently seen SAFE envelopes.
const MAX_ENTITIES: usize = 32768;
const MAX_SEEN: usize = 65536;
const MAX_SOUNDS: usize = 64;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
// Older semantic events use snake_case. The TUI shares the Player, Monster
// and Item labels (and their colors) with the other game plugins.
#[serde(rename_all(serialize = "snake_case"))]
enum Kind {
    Door,
    Gate,
    Lever,
    TimedLever,
    Button,
    Chest,
    ChestLid,
    Trap,
    SpearTrap,
    Boulder,
    Player,
    Ghost,
    Monster,
    Follower,
    Item,
    Exit,
    DoorFrame,
    Torch,
    Campfire,
    Fountain,
    Sink,
    PressurePlate,
    Gold,
    Crystal,
    Pedestal,
    Shrine,
    Station,
    Cauldron,
    Workbench,
    Mailbox,
    Arrow,
    Projectile,
    Magic,
    Teleporter,
    Decoration,
    Particle,
    Decoy,
    Liquid,
    Blood,
    AssistShrine,
    DaedalusShrine,
    Bell,
    WallLock,
    Breakable,
    Wall,
    Vendor,
    Loot,
    Sign,
    Furniture,
    Web,
    LightSource,
    Trigger,
    Headstone,
    LeafPile,
    Portal,
    #[default]
    Unknown,
}

impl Kind {
    // The viewer's type filter groups related objects. Keep the specific
    // kind for the row, packet details and action-specific skill decoding.
    fn group(self) -> &'static str {
        match self {
            Self::Ghost | Self::Player => "Player",
            Self::Monster | Self::Vendor => "NPC",
            Self::Follower => "Follower",
            Self::Item | Self::Gold | Self::Loot => "Item",
            Self::Arrow
            | Self::Projectile
            | Self::Magic
            | Self::Particle
            | Self::Liquid
            | Self::Blood
            | Self::Web => "Effect",
            Self::Unknown => "Unknown",
            _ => "GameObject",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Door => "Door",
            Self::Gate => "Gate",
            Self::Lever => "Lever",
            Self::TimedLever => "TimedLever",
            Self::Button => "Button",
            Self::Chest => "Chest",
            Self::ChestLid => "ChestLid",
            Self::Trap => "Trap",
            Self::SpearTrap => "SpearTrap",
            Self::Boulder => "Boulder",
            Self::Player => "Player",
            Self::Ghost => "Ghost",
            Self::Monster => "Monster",
            Self::Follower => "Follower",
            Self::Item => "Item",
            Self::Exit => "Exit",
            Self::DoorFrame => "DoorFrame",
            Self::Torch => "Torch",
            Self::Campfire => "Campfire",
            Self::Fountain => "Fountain",
            Self::Sink => "Sink",
            Self::PressurePlate => "PressurePlate",
            Self::Gold => "Gold",
            Self::Crystal => "Crystal",
            Self::Pedestal => "Pedestal",
            Self::Shrine => "Shrine",
            Self::Station => "Station",
            Self::Cauldron => "Cauldron",
            Self::Workbench => "Workbench",
            Self::Mailbox => "Mailbox",
            Self::Arrow => "Arrow",
            Self::Projectile => "Projectile",
            Self::Magic => "Magic",
            Self::Teleporter => "Teleporter",
            Self::Decoration => "Decoration",
            Self::Particle => "Particle",
            Self::Decoy => "Decoy",
            Self::Liquid => "Liquid",
            Self::Blood => "Blood",
            Self::DaedalusShrine => "DaedalusShrine",
            Self::AssistShrine => "AssistShrine",
            Self::Bell => "Bell",
            Self::WallLock => "WallLock",
            Self::Breakable => "Breakable",
            Self::Wall => "Wall",
            Self::Vendor => "Vendor",
            Self::Loot => "Loot",
            Self::Sign => "Sign",
            Self::Furniture => "Furniture",
            Self::Web => "Web",
            Self::LightSource => "LightSource",
            Self::Trigger => "Trigger",
            Self::Headstone => "Headstone",
            Self::LeafPile => "LeafPile",
            Self::Portal => "Portal",
            Self::Unknown => "Unknown",
        }
    }
}

// Activity is rendered from a saved packet. Use the same type labels as the
// live list even if that UID has subsequently disappeared or been reused.
pub(super) fn type_label(value: &Value) -> Option<&'static str> {
    Kind::deserialize(value).ok().map(Kind::group)
}

#[derive(Default)]
struct Object {
    kind: Kind,
    // Updates for level objects can arrive without a prior ENTU. An unknown
    // position must never participate in a sound match at the origin.
    position: Option<(f64, f64)>,
    sprite: Option<u64>,
    tick: Option<u32>,
    confirmed: bool,
    fields: Map<String, Value>,
}

#[derive(Clone, Copy)]
struct Sound {
    kind: Kind,
    open: Option<bool>,
    x: f64,
    y: f64,
    at: Instant,
    sound: u64,
    sequence: Option<u32>,
    emitter: Option<u64>,
}

/// Stateful decoder, also usable on chronological JSON replay records.
#[derive(Default)]
pub struct EventTracker {
    objects: HashMap<u64, Object>,
    seen: HashMap<(u8, u32), Instant>,
    order: VecDeque<((u8, u32), Instant)>,
    sounds: VecDeque<Sound>,
    vendor: Option<u64>,
    debris: Option<debris::Debris>,
    roster: roster::Roster,
    pending_lids: VecDeque<correlation::LidUpdate>,
    level: Option<(u64, u64, u64, u64)>,
    previous_floor: Option<((u64, u64, u64, u64), Instant)>,
    map: maps::MapHints,
    player: Option<u64>,
    names: [Option<String>; LOBBY_SLOTS],
    avatars: [Option<u64>; LOBBY_SLOTS],
    ping: Option<(u64, u64, u64, Instant)>,
    last_switch: Option<(u64, Instant)>,
    removed: HashSet<u64>,
    hp: Option<i64>,
}

fn n(v: &Value, k: &str) -> Option<u64> {
    v.get(k)?.as_u64()
}

fn i(v: &Value, k: &str) -> Option<i64> {
    let a = v.get(k)?;
    a.as_i64().or_else(|| a.as_u64().map(|x| x as i64))
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k)?.as_f64()
}

fn payload(v: &mut Value) -> &mut Value {
    if v.get("packet").is_some_and(Value::is_object) {
        &mut v["packet"]
    } else {
        v
    }
}

fn event(
    ty: &str,
    object_type: impl Serialize,
    uid: Option<u64>,
    actor: Option<u64>,
    state: Value,
    confidence: &str,
    description: &str,
) -> Value {
    json!({"type":ty,"object_type":object_type,"object_uid":uid,"actor_uid":null,"actor_slot":actor,"state":state,"confidence":confidence,"description":description})
}

// net.cpp::clientActions first checks the sprite and player head table
// (actplayer.cpp::isPlayerHeadSprite), then signed skill[2] markers.
// Negative markers can pack additional attributes above their low byte.
fn kind(v: &Value) -> Kind {
    let sprite = n(v, "sprite").unwrap_or(u64::MAX);
    let code = n(v, "skill_2").map(|x| x as u32 as i32);
    // clientActions uses the signed skill[2] behavior marker. The model
    // of an item or monster can also appear on an editor decoration.
    match code {
        Some(-4) => {
            return if sprite == 217 {
                Kind::Vendor
            } else {
                Kind::Monster
            };
        }
        Some(-5) => return Kind::Item,
        Some(marker) if marker < 0 && marker as u8 == 25 => return Kind::Decoration,
        _ => {}
    }
    match sprite {
        1 | 1163..=1169 | 1631 => Kind::DoorFrame,
        2 | 1162 => Kind::Door,
        3 => Kind::Torch,
        130 | 1379 => Kind::Gold,
        // clientActions sets NOUPDATE on the blood pool model variants.
        160 | 203 | 212..=214 | 681 | 682 | 1398..=1400 => Kind::Blood,
        // entity.cpp creates individual web pools as 862, separate from
        // the breakable cobweb collider in the editor.
        862 => Kind::Web,
        273 => Kind::Decoration,
        162 => Kind::Campfire,
        174 => Kind::Magic,
        629 | 632 | 633 | 674..=677 | 1585..=1592 => Kind::Decoration,
        1786 => Kind::Liquid,
        1809 => Kind::Particle,
        163 => Kind::Fountain,
        164 => Kind::Sink,
        188 => Kind::Chest,
        217 => Kind::Vendor,
        224 => Kind::Headstone,
        245 => Kind::Boulder,
        271 | 272 | 626..=628 | 630 => Kind::Furniture,
        577 | 578 | 587 => Kind::Crystal,
        601..=605 => Kind::Pedestal,
        1192 | 1193 => Kind::Shrine,
        1480 | 1481 => Kind::DaedalusShrine,
        1484 => Kind::AssistShrine,
        // The rope (1478) and the swinging bell (1475) have separate UIDs.
        1475..=1478 => Kind::Bell,
        1913 => Kind::LeafPile,
        1154..=1161 => Kind::WallLock,
        1622 => Kind::Cauldron,
        1617 => Kind::Workbench,
        1619 | 1620 => Kind::Mailbox,
        186 => Kind::Gate,
        184 | 185 => Kind::Lever,
        585 | 586 => Kind::TimedLever,
        1151..=1153 => Kind::Button,
        216 | 1790 => Kind::ChestLid,
        282 => Kind::SpearTrap,
        667 | 668 => Kind::Trap,
        161 | 253 => Kind::Exit,
        254..=257 | 278..=281 | 614 => Kind::Portal,
        618 | 619 => Kind::Teleporter,
        1238..=1242 => Kind::Ghost,
        113..=117
        | 125..=129
        | 332
        | 333
        | 341..=346
        | 354..=359
        | 367..=372
        | 380..=385
        | 686
        | 694
        | 702
        | 710
        | 718
        | 726
        | 734
        | 742
        | 752
        | 756
        | 760
        | 768
        | 770
        | 814
        | 817
        | 823
        | 827
        | 1001
        | 1043
        | 1044
        | 1049
        | 1963
        | 1964
        | 1992
        | 1993
        | 1997
        | 1998
        | 2014..=2019
        | 2047
        | 2048
        | 2213
        | 2214
            if code.is_some_and(|c| (0..4).contains(&c)) =>
        {
            Kind::Player
        }
        _ => match code {
            Some(-7) => Kind::Decoration,
            Some(-8) => Kind::Projectile,
            Some(-9) => Kind::Liquid,
            Some(-14) => Kind::Decoy,
            Some(-12..=-10) => Kind::Magic,
            Some(-6 | -13 | -18) => Kind::Particle,
            Some(-16) => Kind::Boulder,
            Some(-15) => Kind::Trap,
            Some(marker) if marker < 0 => match marker as u8 {
                17 => Kind::Arrow,
                19..=23 => Kind::Particle,
                24 => Kind::Magic,
                26 => Kind::Teleporter,
                _ => Kind::Unknown,
            },
            _ => Kind::Unknown,
        },
    }
}

// In LAN captures IDs 21 and 22 occur for both doors and chests. Volume
// distinguishes the observed variants when paired with an ENTS update.
fn sound_kind(id: u64, vol: u64) -> Option<(Kind, Option<bool>, &'static str)> {
    Some(match (id, vol) {
        (28, 64) => (Kind::Unknown, None, "Impact sound"),
        (21, 96) => (Kind::Door, Some(true), "Door opening sound"),
        (22, 96) => (Kind::Door, Some(false), "Door closing sound"),
        (21, 64) => (Kind::ChestLid, Some(true), "Chest opening sound"),
        (22, 64) => (Kind::ChestLid, Some(false), "Chest closing sound"),
        (81, 64) => (Kind::Gate, Some(true), "Gate opening sound"),
        // 82 is also used by spear traps. Never identify an unknown UID from it alone.
        (82, 64) => (Kind::Unknown, Some(false), "Gate or spear trap sound"),
        // 52 is emitted at the drinker's position, not at the water source.
        (52, 64) => (Kind::Unknown, None, "Drinking sound"),
        (150, 128) => (Kind::Trap, None, "Boulder released"),
        (132, 64) => (Kind::Sink, None, "Sink depleted sound"),
        (56, 64) => (Kind::Lever, None, "Lever or button sound"),
        (152, 64) => (Kind::Unknown, None, "Locked object sound"),
        (239..=241, 96) => (Kind::Trap, None, "Possible arrow trap firing sound"),
        (252, 128) => (Kind::Trap, None, "Possible magic trap sound"),
        (136 | 153, 128) => (Kind::Trap, None, "Possible summon trap sound"),
        _ => return None,
    })
}

fn state_event(k: Kind, uid: u64, skill: u64, val: i64, confidence: &str) -> Option<Value> {
    let (ty, state, desc) = match (k, skill, val) {
        (Kind::Door, 3, 0) => ("door.closed", json!("closed"), "Door closed"),
        (Kind::Door, 3, 1 | 2) => ("door.opened", json!("open"), "Door opened"),
        (Kind::Gate, 3, 0) => ("gate.closed", json!("closed"), "Gate closed"),
        (Kind::Gate, 3, 1) => ("gate.opened", json!("open"), "Gate opened"),
        (Kind::ChestLid, 1, 0) => ("chest.closed", json!("closed"), "Chest lid closed"),
        (Kind::ChestLid, 1, 1) => ("chest.opened", json!("open"), "Chest lid opened"),
        (Kind::Lever | Kind::TimedLever, 0, 0) => (
            "lever.deactivated",
            json!("off"),
            "Lever or button power off",
        ),
        (Kind::Lever | Kind::TimedLever, 0, 1) => {
            ("lever.activated", json!("on"), "Lever or button power on")
        }
        (Kind::TimedLever, 1, 0..=4) => (
            "lever.timer_state",
            json!(val),
            "Timed lever position or countdown",
        ),
        (Kind::Button, 0, 0) => ("button.released", json!("released"), "Wall button released"),
        (Kind::Button, 0, 1) => ("button.pressed", json!("pressed"), "Wall button pressed"),
        // actAssistShrine stores the interacting avatar's UID, not its slot.
        (Kind::AssistShrine, 0, 0) => (
            "shrine.released",
            json!("available"),
            "Assist shrine released",
        ),
        (Kind::AssistShrine, 0, 1..=2147483647) => (
            "shrine.in_use",
            json!("in use"),
            "Player using assist shrine",
        ),
        // actDaedalusShrine counts skill[7] down in 50 Hz game ticks.
        (Kind::DaedalusShrine, 7, 0) => ("shrine.ready", json!("ready"), "Daedalus shrine ready"),
        (Kind::DaedalusShrine, 7, 1..) => (
            "shrine.cooldown",
            json!("cooldown"),
            "Daedalus shrine recharging",
        ),
        (Kind::Sink, 0, 1..) => ("sink.used", json!(val), "Sink uses remaining"),
        (Kind::SpearTrap, 3, 1) => ("trap.triggered", json!("extended"), "Spear trap activated"),
        (Kind::SpearTrap, 3, 0) => ("trap.retracted", json!("retracted"), "Spear trap retracted"),
        (Kind::SpearTrap, 4, _) => ("trap.state_changed", json!(val), "Spear trap state changed"),
        (Kind::Trap, 0, _) => ("trap.state_changed", json!(val), "Trap state changed"),
        (Kind::Pedestal, 0, 0) => ("pedestal.emptied", json!("empty"), "Orb removed"),
        (Kind::Pedestal, 0, 1..=4) => ("pedestal.occupied", json!("occupied"), "Orb placed"),
        (Kind::Pedestal, 1, 1..=4) => ("pedestal.type", json!(val), "Orb pedestal identified"),
        (Kind::Station | Kind::Cauldron | Kind::Workbench | Kind::Mailbox, 6, 0) => {
            ("station.closed", json!("available"), "Station released")
        }
        (Kind::Station | Kind::Cauldron | Kind::Workbench | Kind::Mailbox, 6, 1..=2147483647) => {
            ("station.in_use", json!("in use"), "Player using station")
        }
        (Kind::Campfire, 3, 0) => (
            "campfire.extinguished",
            json!("extinguished"),
            "Campfire extinguished",
        ),
        (Kind::Sink, 0, 0) => ("sink.depleted", json!("empty"), "Sink depleted"),
        (Kind::Fountain, 0, 0) => ("fountain.depleted", json!("empty"), "Fountain depleted"),
        (Kind::LightSource, 10, 1) => ("light.on", json!("on"), "Light source enabled"),
        (Kind::LightSource, 10, 0) => ("light.off", json!("off"), "Light source disabled"),
        (Kind::Item | Kind::Loot, 18, 1) => (
            "item.settled",
            json!("stationary"),
            "Dropped item came to rest",
        ),
        (Kind::Item, 18, 0) => ("item.moving", json!("moving"), "Item is moving"),
        (Kind::PressurePlate, 0, 1) => ("plate.triggered", json!("on"), "Pressure plate triggered"),
        (Kind::PressurePlate, 0, 0) => ("plate.reset", json!("off"), "Pressure plate reset"),
        (Kind::Monster, 42, slot) if (0..LOBBY_SLOTS as i64).contains(&slot) => (
            "monster.ally_state",
            json!(slot),
            "Follower assigned to player",
        ),
        (Kind::Monster, 42, slot) if slot == i64::from(u32::MAX) => {
            ("monster.ally_state", json!(-1), "Follower released")
        }
        _ => return None,
    };
    Some(event(ty, k, Some(uid), None, state, confidence, desc))
}

fn add_position(e: &mut Value, o: &Object) {
    if let Some((x, y)) = o.position {
        e["position"] = json!({"x":x,"y":y});
    }
    e["sprite"] = json!(o.sprite);
}

fn item_name(id: u64) -> Option<&'static str> {
    if let Some(name) = LOCAL.item(id) {
        return Some(name);
    }
    // Common v5.0.2 item IDs remain readable on machines without game data.
    Some(match id {
        0 => "Wooden Shield",
        1 => "Quarterstaff",
        5 => "Bronze Shield",
        7 => "Iron Spear",
        9 => "Iron Mace",
        58 => "Extra Healing Potion",
        59 => "Healing Potion",
        60 => "Cure Ailment Potion",
        62 => "Restore Magic Potion",
        148 => "Torch",
        149 => "Lantern",
        186 => "Crystal Shard",
        288 => "Death Box",
        106 => "Cold Spellbook",
        107 => "Fireball Spellbook",
        108 => "Light Spellbook",
        121 => "Healing Spellbook",
        123 => "Cure Ailment Spellbook",
        125 => "Rock",
        142 => "Glass Gem",
        154 => "Bread",
        155 => "Cream Pie",
        156 => "Cheese",
        157 => "Apple",
        158 => "Meat",
        159 => "Fish",
        160 => "Tin",
        249 => "Troll's Blood Spellbook",
        _ => return None,
    })
}

fn monster_name(id: u64) -> Option<&'static str> {
    const NAMES: &[&str] = &[
        "Nothing",
        "Human",
        "Rat",
        "Goblin",
        "Slime",
        "Troll",
        "Bat",
        "Spider",
        "Ghoul",
        "Skeleton",
        "Scorpion",
        "Imp",
        "Crab",
        "Gnome",
        "Demon",
        "Succubus",
        "Mimic",
        "Lich",
        "Minotaur",
        "Devil",
        "Shopkeeper",
        "Kobold",
        "Scarab",
        "Crystal Golem",
        "Incubus",
        "Vampire",
        "Shadow",
        "Cockatrice",
        "Insectoid",
        "Goatman",
        "Automaton",
        "Ice Lich",
        "Fire Lich",
        "Sentrybot",
        "Spellbot",
        "Gyrobot",
        "Dummybot",
        "Bugbear",
        "Dryad",
        "Myconid",
        "Salamander",
        "Gremlin",
        "Revenant Skull",
        "Minimimic",
        "Adorcised Weapon",
        "Flame Elemental",
        "Hologram",
        "Moth",
        "Earth Elemental",
        "Duck",
    ];
    NAMES.get(usize::try_from(id).ok()?).copied()
}

fn flag_name(id: u64) -> Option<&'static str> {
    Some(match id {
        1 => "bright",
        2 => "invisible",
        3 => "no_update",
        4 => "update_needed",
        5 => "genius",
        6 => "overdraw",
        7 => "sprite",
        8 => "blocks_sight",
        9 => "burning",
        10 => "burnable",
        11 => "unclickable",
        12 => "passable",
        14 => "user_flag_1",
        15 => "user_flag_2",
        16 => "invisible_dither",
        17 => "noclip_walls",
        18 => "noclip_creatures",
        19 => "skip_culling",
        20 => "stasis_dither",
        _ => return None,
    })
}

/// Stateless semantics for outgoing requests and incoming observations which
/// do not need a world mirror. A request is never labeled a successful action.
pub(super) fn describe(op: &str, value: &mut Value, direction: PacketType) {
    let v = payload(value);
    let player = n(v, "player");
    let uid = n(v, "uid");
    let outgoing = direction == PacketType::Outgoing;
    let mut e = match op {
        Opcode::CKIR | Opcode::CKOR if outgoing && uid.is_some() => event(
            "interaction.requested",
            "entity",
            uid,
            player,
            json!(if op == Opcode::CKIR {
                "in_range"
            } else {
                "out_of_range"
            }),
            "request",
            "Client requested interaction",
        ),
        Opcode::ATAK if outgoing && player.is_some() => event(
            "combat.attack_requested",
            "player",
            None,
            player,
            json!({"pose":n(v,"pose"),"charge":n(v,"charge"),"weapon":n(v,"weapon")}),
            "request",
            "Client requested attack",
        ),
        Opcode::SPEL if outgoing && player.is_some() => event(
            "combat.cast_requested",
            "spell",
            n(v, "target_uid"),
            player,
            json!({"spell_id":n(v,"spell"),"spellbook":n(v,"spellbook")}),
            "request",
            "Client requested spell cast",
        ),
        Opcode::USEI | Opcode::DROP | Opcode::EQUI | Opcode::EQUS
            if outgoing && player.is_some() =>
        {
            event(
                match op {
                    Opcode::USEI => "item.use_requested",
                    Opcode::DROP => "item.drop_requested",
                    _ => "item.equip_requested",
                },
                "item",
                None,
                player,
                json!({"item_type":n(v,"item_type"),"count":n(v,"count")}),
                "request",
                "Client inventory action requested",
            )
        }
        Opcode::LOOT if outgoing && player.is_some() => event(
            "item.death_box_open_requested",
            "item",
            None,
            player,
            json!({"appearance":n(v,"appearance")}),
            "request",
            "Client requested opening owned death box",
        ),
        Opcode::RCIT if outgoing && player.is_some() => event(
            "chest.take_requested",
            "item",
            None,
            player,
            json!({"item_type":n(v,"item_type"),"count":n(v,"count")}),
            "request",
            "Client requested chest transfer",
        ),
        Opcode::CHST if !outgoing => event(
            "chest.opened",
            "chest",
            uid,
            None,
            json!({"chest_type_flag":n(v,"chest_type_flag")}),
            "confirmed",
            "Server opened chest",
        ),
        Opcode::CITM if !outgoing => event(
            "chest.item_descriptor",
            "item",
            None,
            None,
            json!({"item_type":n(v,"item_type"),"count":n(v,"count")}),
            "confirmed",
            "Server announced chest item",
        ),
        Opcode::SHLD if player.is_some() => event(
            "player.shield_state",
            "player",
            None,
            player,
            json!(n(v, "active")),
            if outgoing { "request" } else { "confirmed" },
            "Shield state",
        ),
        Opcode::PMOV | Opcode::GMOV if !outgoing && f(v, "x").is_some() => event(
            "movement.corrected",
            "player",
            None,
            None,
            json!({"x":f(v,"x"),"y":f(v,"y")}),
            "confirmed",
            "Server corrected movement",
        ),
        Opcode::UDIE if !outgoing && n(v, "killer_type").is_some() => event(
            "player.died",
            "player",
            None,
            None,
            json!({"killer_type":n(v,"killer_type")}),
            "confirmed",
            "Local player died",
        ),
        Opcode::ITEM | Opcode::ITEQ if !outgoing && n(v, "item_type").is_some() => event(
            "item.received",
            "item",
            None,
            None,
            json!({"item_type":n(v,"item_type"),"count":n(v,"count"),"owner_uid":n(v,"owner_uid")}),
            "confirmed",
            "Server granted item to this client",
        ),
        Opcode::HNGR if n(v, "hunger").is_some() => event(
            "player.hunger",
            "player",
            None,
            None,
            json!(n(v, "hunger")),
            "confirmed",
            "Local hunger updated",
        ),
        Opcode::ENHP if uid.is_some() => {
            let delta = i(v, "old_hp").zip(i(v, "hp")).map(|(old, hp)| old - hp);
            event(
                if delta.is_some_and(|x| x > 0) {
                    "combat.damage"
                } else if delta.is_some_and(|x| x < 0) {
                    "combat.healing"
                } else {
                    "combat.health_updated"
                },
                "entity",
                uid,
                None,
                json!({"hp":i(v,"hp"),"max_hp":i(v,"max_hp"),"hp_loss":delta,"name":v.get("name")}),
                "confirmed",
                "Target health bar update",
            )
        }
        Opcode::UPHP if i(v, "hp").is_some() => event(
            "player.health_updated",
            "player",
            None,
            None,
            json!({"hp":i(v,"hp"),"damage_source_monster_type":n(v,"damage_source")}),
            "confirmed",
            "Local health updated",
        ),
        Opcode::MKIL if n(v, "monster_type").is_some() => event(
            "combat.kill_credit",
            "monster",
            None,
            None,
            json!(n(v, "monster_type")),
            "confirmed",
            "Monster kill credited to this client",
        ),
        Opcode::CHST if uid.is_some() => event(
            "chest.opened_for_client",
            "chest",
            uid,
            None,
            json!("open"),
            "confirmed",
            "Server opened chest inventory for this client",
        ),
        Opcode::EFFE | Opcode::UPEF if v.get("active_effects").is_some() => event(
            "entity.effects_updated",
            if op == Opcode::EFFE {
                "entity"
            } else {
                "player"
            },
            uid,
            None,
            json!(v.get("active_effects")),
            "confirmed",
            "Effect flags updated",
        ),
        Opcode::ENTD if uid.is_some() => event(
            "entity.removed",
            "entity",
            uid,
            None,
            Value::Null,
            "confirmed",
            "Entity removed",
        ),
        Opcode::LVLC | Opcode::LVLR if n(v, "map_seed").is_some() => event(
            "level.snapshot",
            "level",
            None,
            None,
            json!({"number":n(v,"level"),"secret":n(v,"secret_level"),"seed":n(v,"map_seed"),"uid_base":n(v,"last_entity_uid")}),
            "confirmed",
            "Server level data",
        ),
        Opcode::PMAP if n(v, "tile_x").is_some() => event(
            "party.ping",
            "map_tile",
            None,
            player,
            json!({"tile_x":n(v,"tile_x"),"tile_y":n(v,"tile_y")}),
            "confirmed",
            "Minimap ping",
        ),
        Opcode::ENTS if uid.is_some() => event(
            "entity.skill_updated",
            "entity",
            uid,
            None,
            json!({"skill":n(v,"skill"),"value":i(v,"value")}),
            "confirmed",
            "Entity skill updated",
        ),
        Opcode::ENTF if uid.is_some() => event(
            "entity.flag_updated",
            "entity",
            uid,
            None,
            json!({"flag":n(v,"flag"),"flag_name":n(v,"flag").and_then(flag_name),"value":n(v,"value")}),
            "confirmed",
            "Entity flag updated",
        ),
        Opcode::SNDP | Opcode::SNEL => {
            let Some((k, _, desc)) = n(v, "sound")
                .zip(n(v, "volume"))
                .and_then(|(id, vol)| sound_kind(id, vol))
            else {
                return;
            };
            event(
                "world.sound_cue",
                k,
                uid,
                None,
                json!({"sound_id":n(v,"sound"),"volume":n(v,"volume")}),
                "inferred",
                desc,
            )
        }
        Opcode::ITMU if !outgoing && uid.is_some() => event(
            "item.details",
            "item",
            uid,
            None,
            json!({"item_type":n(v,"item_type"),"status":n(v,"status"),"count":n(v,"count"),"beatitude":i(v,"beatitude")}),
            "confirmed",
            "Item descriptor",
        ),
        Opcode::LEAD | Opcode::LDEL if !outgoing && uid.is_some() => {
            let joined = op == Opcode::LEAD;
            event(
                if joined {
                    "follower.joined"
                } else {
                    "follower.left"
                },
                "follower",
                uid,
                None,
                json!({"monster_type":n(v,"monster_type")}),
                "confirmed",
                if joined {
                    "Follower joined"
                } else {
                    "Follower left"
                },
            )
        }
        Opcode::NPCI | Opcode::NPCU if uid.is_some() => event(
            "follower.health_updated",
            "follower",
            uid,
            None,
            json!({"hp":i(v,"hp"),"max_hp":i(v,"max_hp"),"monster_type":n(v,"monster_type")}),
            "confirmed",
            "Follower state updated",
        ),
        Opcode::SKIL if n(v, "proficiency").is_some() => event(
            "player.skill_updated",
            "player",
            None,
            None,
            json!({"proficiency":n(v,"proficiency"),"value":n(v,"proficiency_value")}),
            "confirmed",
            "Proficiency updated",
        ),
        Opcode::MAPT if n(v, "tile_x").is_some() => event(
            "map.tile_attributes_updated",
            "map_tile",
            None,
            None,
            json!({"tile_x":n(v,"tile_x"),"tile_y":n(v,"tile_y"),"layer":n(v,"layer"),"set":n(v,"flags_set"),"remove":n(v,"flags_removed")}),
            "confirmed",
            "Map tile attributes updated",
        ),
        Opcode::STRT | Opcode::RSTR if n(v, "game_key").is_some() => event(
            if op == Opcode::RSTR {
                "session.restarted"
            } else {
                "session.started"
            },
            "session",
            None,
            None,
            json!(n(v, "game_key")),
            "confirmed",
            if op == Opcode::RSTR {
                "Game session restarted"
            } else {
                "Game session started"
            },
        ),
        _ => return,
    };
    if let Some((x, y)) = f(v, "x").zip(f(v, "y")) {
        e["position"] = json!({"x":x,"y":y});
    }
    if let Some(item) = n(v, "item_type").and_then(item_name) {
        e["item_name"] = json!(item);
    }
    if let Some(monster) = n(v, "monster_type").and_then(monster_name) {
        e["monster_name"] = json!(monster);
    }
    v["event"] = e;
}

impl EventTracker {
    // Entity IDs can be reused after a level change or restart. The lobby
    // and SAFE sequence numbers survive a restart on the same connection.
    fn reset_world(&mut self) {
        self.objects.clear();
        self.avatars.fill(None);
        self.sounds.clear();
        self.pending_lids.clear();
        self.map = Default::default();
        self.previous_floor = None;
        self.vendor = None;
        self.debris = None;
        self.roster = Default::default();
        self.removed.clear();
        self.last_switch = None;
        self.ping = None;
        self.hp = None;
    }

    // There is no dedicated exit request tag. Match a player's recent ping
    // to the localized MSGS text observed on LAN. Two seconds is a local limit.
    fn exit_ping(&self, fields: &Value, now: Instant) -> Option<(u64, u64, u64)> {
        let (player, x, y, sent_at) = self.ping?;
        if n(fields, "message_type") != Some(128)
            || now.saturating_duration_since(sent_at) >= Duration::from_secs(2)
        {
            return None;
        }
        let name = self.names.get(player as usize)?.as_deref()?;
        let text = fields.get("message")?.as_str()?.strip_prefix(name)?;
        match text {
            " is at the exit." | " wants to leave the level." | " ist am Ausgang." => {
                Some((player, x, y))
            }
            _ => None,
        }
    }

    pub(super) fn repeated(&mut self, sender: u8, sequence: u32, now: Instant) -> bool {
        // Keep the retransmission history for one minute per connection.
        while self.order.front().is_some_and(|(_, at)| {
            now.saturating_duration_since(*at) >= Duration::from_secs(60)
                || self.order.len() >= MAX_SEEN
        }) {
            if let Some((key, at)) = self.order.pop_front()
                && self.seen.get(&key) == Some(&at)
            {
                self.seen.remove(&key);
            }
        }
        let key = (sender, sequence);
        self.order.push_back((key, now));
        self.seen.insert(key, now).is_some()
    }

    /// A retransmitted SAFE packet gets an event but must not update state twice.
    fn annotate(&mut self, op: &str, value: &mut Value, now: Instant) {
        if value["retransmission"] == true {
            describe(op, value, PacketType::Incoming);
            let p = payload(value);
            if p.get("event").is_some() {
                p["event"]["retransmission"] = json!(true);
            }
            return;
        }
        describe(op, value, PacketType::Incoming);
        let sequence = n(value, "sequence").map(|s| s as u32);
        let v = payload(value);
        if v["decoded"] == false {
            return;
        }
        if let Some((floor, at)) = self.previous_floor {
            // RSTR can precede one final periodic LVLC and deltas for
            // the old level. Ignore this overlap for at most one 3 s poll.
            if now.saturating_duration_since(at) > Duration::from_secs(3) {
                self.previous_floor = None;
            } else if op == Opcode::LVLC
                && n(v, "level") == Some(floor.0)
                && n(v, "secret_level") == Some(floor.1)
                && n(v, "map_seed") == Some(floor.2)
                && n(v, "last_entity_uid") == Some(floor.3)
            {
                v["previous_level_check"] = true.into();
                return;
            } else if matches!(
                op,
                Opcode::ENTU
                    | Opcode::ENTS
                    | Opcode::ENFS
                    | Opcode::ENTD
                    | Opcode::ENTF
                    | Opcode::ENTB
                    | Opcode::BDYI
                    | Opcode::ENTA
                    | Opcode::ENSF
                    | Opcode::EFFE
                    | Opcode::ENHP
            ) && n(v, "uid").is_some_and(|id| id >= floor.3)
                && floor.3 > 1
            {
                v["stale_entity_update"] = true.into();
                return;
            }
        }
        self.track_debris(op, v, now, sequence);
        self.sounds
            .retain(|s| now.saturating_duration_since(s.at) <= CORRELATION);
        match op {
            Opcode::HELO => {
                if let Some(p) = n(v, "player") {
                    self.player = Some(p);
                }
                if let Some(ps) = v.get("players").and_then(Value::as_array) {
                    for (j, p) in ps.iter().take(LOBBY_SLOTS).enumerate() {
                        self.names[j] = p
                            .get("name")
                            .and_then(Value::as_str)
                            .filter(|name| !name.is_empty() && p["disconnected"] != 1)
                            .map(str::to_owned);
                    }
                }
            }
            Opcode::JOIN | Opcode::PLYR => {
                if let Some(p) = n(v, "player").filter(|p| *p < LOBBY_SLOTS as u64) {
                    self.names[p as usize] =
                        v.get("name").and_then(Value::as_str).map(str::to_owned);
                }
            }
            Opcode::STRT | Opcode::RSTR if n(v, "game_key").is_some() => {
                let previous = self.level;
                self.reset_world();
                self.level = None;
                if op == Opcode::RSTR && n(v, "load_savegame") == Some(0) {
                    self.previous_floor = previous
                        .filter(|(floor, secret, _, _)| *floor != 0 || *secret != 0)
                        .map(|p| (p, now));
                }
                // menu.cpp starts a new game on normal level zero with UID 1.
                // A saved game needs the actual level from LVLC first.
                if n(v, "load_savegame") == Some(0) {
                    self.load_map(0, 0, 0, 1);
                }
            }
            Opcode::LVLC | Opcode::LVLR => {
                if let Some(level) = n(v, "level")
                    .zip(n(v, "secret_level"))
                    .zip(n(v, "map_seed"))
                    .zip(n(v, "last_entity_uid"))
                    .map(|(((a, b), c), d)| (a, b, c, d))
                    // game.cpp uses LVLC for routine checks. LVLR forces
                    // changeLevel() even when the map identity is unchanged.
                    && (self.level != Some(level) || op == Opcode::LVLR)
                {
                    let first = self.level.is_none();
                    let standard = v["custom_map"].as_str().is_some_and(str::is_empty);
                    // The initial periodic LVLC can follow real updates and
                    // removals on the starting floor. Keep those observations.
                    let initial_check = first
                        && op == Opcode::LVLC
                        && standard
                        && level.0 == 0
                        && level.1 == 0
                        && level.3 == 1;
                    if !initial_check {
                        let continuing = standard && !first && op == Opcode::LVLC;
                        let roster =
                            continuing.then(|| roster::Roster::continuing(self.objects.values()));
                        self.reset_world();
                        if let Some(roster) = roster {
                            self.roster = roster;
                        }
                    }
                    self.previous_floor = None;
                    self.level = Some(level);
                    if standard {
                        self.roster.start(level, now);
                    }
                    if standard && (!initial_check || !self.map.loaded) {
                        self.load_map(level.0, level.1, level.2, level.3);
                    }
                    v["event"]["type"] = json!(if op == Opcode::LVLR {
                        "level.reloaded"
                    } else if first {
                        "level.initialized"
                    } else {
                        "level.changed"
                    });
                }
            }
            Opcode::ENTU => {
                self.snapshot(v);
                if v["stale_entity_update"] == true {
                    return;
                }
                self.plate_contact(v, now);
                if v["entered_view"] == true {
                    if (n(v, "skill_2") == Some((-4_i32) as u32 as u64)
                        || n(v, "editor_sprite") == Some(10))
                        && let Some(uid) = n(v, "uid")
                    {
                        self.remember_population(uid, now);
                    }
                    if n(v, "skill_2") == Some((-16_i32) as u32 as u64) {
                        self.falling_boulder(v, now);
                    } else if kind(v) == Kind::Arrow {
                        self.arrow(v, now);
                    }
                }
            }
            Opcode::ENTD => self.remove_entity(v),
            Opcode::SNEL if self.station_sound(v, now) => {}
            Opcode::SNDP | Opcode::SNEL => self.track_sound(v, now, sequence),
            Opcode::MAGE => self.map.fountain_effect = sequence,
            Opcode::ENHP => self.impact(v, sequence),
            Opcode::SUMM => {
                self.track_summon(v);
                if let Some(uid) = n(v, "uid") {
                    self.roster.spawn(uid, now);
                }
            }
            Opcode::ENTS => self.track_skill(v, now, sequence),
            Opcode::ENTF => {
                if let Some(uid) = n(v, "uid")
                    && let Some(o) = self.objects.get(&uid)
                {
                    v["event"]["object_type"] = json!(o.kind);
                    add_position(&mut v["event"], o);
                }
            }
            Opcode::PMAP => {
                if let Some((p, (x, y))) = n(v, "player").zip(n(v, "tile_x").zip(n(v, "tile_y")))
                    && n(v, "ping_type") == Some(0)
                    && n(v, "radius") == Some(0)
                {
                    self.ping = Some((p, x, y, now));
                }
            }
            Opcode::MSGS => {
                if let Some((player, x, y)) = self.exit_ping(v, now) {
                    v["event"] = event(
                        "party.exit_requested",
                        "exit",
                        None,
                        Some(player),
                        json!({"tile_x":x,"tile_y":y}),
                        "inferred",
                        "Party member requested floor exit",
                    );
                    self.mark_exit(v, x, y);
                    self.ping = None;
                }
            }
            Opcode::UPHP => {
                if let Some(hp) = i(v, "hp") {
                    if let Some(old) = self.hp {
                        v["event"]["state"]["hp_loss"] = json!(old - hp);
                    }
                    self.hp = Some(hp);
                }
            }
            Opcode::STAT => {
                if let Some(hp) = self
                    .player
                    .and_then(|p| v.get("players")?.get(p as usize))
                    .and_then(|p| i(p, "hp"))
                {
                    self.hp = Some(hp);
                }
            }
            _ => {}
        }
        if matches!(
            op,
            Opcode::UDIE
                | Opcode::UPHP
                | Opcode::HNGR
                | Opcode::ITEM
                | Opcode::CHST
                | Opcode::UPEF
                | Opcode::MKIL
        ) && v.get("event").is_some()
        {
            v["event"]["recipient_slot"] = json!(self.player);
        }
    }
}

// Replay may run much faster than the original session. Use the record's
// timestamp for sound correlation, exit pings and SAFE duplicate expiry.
#[cfg(feature = "replay")]
struct ReplayOrigin(i64, Instant);

#[cfg(not(feature = "replay"))]
pub(super) fn observation_time(_: &mut CtxMap) -> Instant {
    Instant::now()
}

#[cfg(feature = "replay")]
pub(super) fn observation_time(ctx: &mut CtxMap) -> Instant {
    use crate::plugins::utils::replay::ReplayTime;
    if let Some(&ReplayTime(ms)) = ctx.get::<ReplayTime>() {
        let start = ctx
            .entry::<ReplayOrigin>()
            .or_insert_with(|| ReplayOrigin(ms, Instant::now()));
        let elapsed = Duration::from_millis(ms.saturating_sub(start.0).max(0) as u64);
        return start.1.checked_add(elapsed).unwrap_or(start.1);
    }
    Instant::now()
}

pub(super) struct EventProcessor;

impl Processor for EventProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        // Read optional local data once, outside the per-packet handler.
        std::sync::LazyLock::force(&LOCAL);
        ctx.insert(EventTracker::default());
        #[cfg(feature = "replay")]
        ctx.remove::<ReplayOrigin>();
        Ok(())
    }

    fn get_handlers(
        &mut self,
        _: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        // Run after the protocol handlers. Even an opaque message gets its
        // meaning and a range for any undecoded bytes.
        Ok(vec![Box::new(Observe)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        frame::describe(packet, None, Instant::now()).map(drop)
    }
}

struct Observe;

#[async_trait]
impl PacketHandler for Observe {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut ctx = context.write().await;
        let now = observation_time(&mut ctx);
        if frame::describe(packet, ctx.get_mut::<EventTracker>(), now)? {
            // The tracker already committed the delta under this lock. Capture
            // pinned fields now, before another datagram can change the UID.
            crate::client::plugin::notify_observer(super::PLUGIN_LABEL, &ctx);
        }
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_release_needs_both_motion_flags_on_one_object() {
        let mut tr = EventTracker::default();
        let now = Instant::now();
        // Shopkeepers also use skill 18. An isolated update is ambiguous.
        for (uid, skill) in [(321, 18), (322, 19)] {
            tr.observe(
                Opcode::ENTS,
                &mut json!({"uid":uid,"skill":skill,"value":0}),
                now,
            );
            assert_eq!(tr.objects[&uid].kind, Kind::Unknown);
        }
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":321,"skill":19,"value":0}),
            now,
        );
        assert_eq!(tr.objects[&321].kind, Kind::Item);
        assert_eq!(tr.objects[&321].fields["stationary"], false);
        assert_eq!(tr.objects[&322].kind, Kind::Unknown);
    }

    #[test]
    fn restart_clears_world_but_keeps_lobby_and_reliable_sequences() {
        let t = Instant::now();
        let mut tracker = EventTracker::default();
        tracker.observe(Opcode::HELO, &mut json!({"player":2}), t);
        tracker.observe(
            Opcode::ENTU,
            &mut json!({"uid":121,"sprite":2,"x":152,"y":424,"server_ticks":1}),
            t,
        );
        let restart = json!({"sender":0,"sequence":5,"packet":{"game_key":10}});
        assert!(!tracker.repeated(0, 5, t));
        tracker.observe(Opcode::RSTR, &mut restart.clone(), t);
        assert_eq!(tracker.player, Some(2));
        let mut update = json!({"uid":121,"skill":3,"value":1});
        tracker.observe(Opcode::ENTS, &mut update, t);
        assert_eq!(update["event"]["type"], "entity.skill_updated");
        let mut duplicate = restart;
        duplicate["retransmission"] = json!(tracker.repeated(0, 5, t));
        tracker.observe(Opcode::RSTR, &mut duplicate, t);
        assert_eq!(duplicate["retransmission"], true);
    }

    #[test]
    fn known_door_state_and_duplicate() {
        let t = Instant::now();
        let mut tr = EventTracker::default();
        let mut ent = json!({"uid":121,"sprite":2,"x":152,"y":424,"server_ticks":1});
        tr.observe(Opcode::ENTU, &mut ent, t);
        let mut p = json!({"sender":0,"sequence":1,"packet":{"uid":121,"skill":3,"value":1}});
        assert!(!tr.repeated(0, 1, t));
        let mut dup = p.clone();
        tr.observe(Opcode::ENTS, &mut p, t);
        assert_eq!(p["packet"]["event"]["type"], "door.opened");
        assert_eq!(p["packet"]["event"]["confidence"], "confirmed");
        assert!(p["packet"]["event"]["actor_uid"].is_null());
        dup["retransmission"] = json!(tr.repeated(0, 1, t));
        tr.observe(Opcode::ENTS, &mut dup, t);
        assert_eq!(dup["retransmission"], true);
    }

    #[test]
    fn captured_lever_and_two_gates() {
        let t = Instant::now();
        let mut tr = EventTracker::default();
        for (sound, x, y, uid, skill, ty) in [
            (56, 232, 280, 120, 0, "lever.activated"),
            (81, 248, 296, 117, 3, "gate.opened"),
            (81, 264, 296, 114, 3, "gate.opened"),
        ] {
            let mut s = json!({"x":x,"y":y,"sound":sound,"volume":64});
            tr.observe(Opcode::SNDP, &mut s, t);
            let mut e = json!({"uid":uid,"skill":skill,"value":1});
            tr.observe(Opcode::ENTS, &mut e, t);
            assert_eq!(e["event"]["type"], ty);
            assert_eq!(e["event"]["confidence"], "inferred");
            if skill == 3 {
                assert_eq!(e["event"]["possible_trigger_uid"], 120);
            }
        }
    }

    #[test]
    fn chest_sound_never_becomes_door() {
        let t = Instant::now();
        let mut tr = EventTracker::default();
        let mut s = json!({"x":10,"y":20,"sound":21,"volume":64});
        tr.observe(Opcode::SNDP, &mut s, t);
        let mut p = json!({"uid":99,"skill":3,"value":1});
        tr.observe(Opcode::ENTS, &mut p, t);
        assert_eq!(p["event"]["type"], "entity.skill_updated");
    }

    #[test]
    fn ambiguous_sounds_stay_generic() {
        let t = Instant::now();
        let mut tr = EventTracker::default();
        for x in [10, 20] {
            let mut s = json!({"x":x,"y":20,"sound":21,"volume":96});
            tr.observe(Opcode::SNDP, &mut s, t);
        }
        let mut e = json!({"uid":1,"skill":3,"value":1});
        tr.observe(Opcode::ENTS, &mut e, t);
        assert_eq!(e["event"]["type"], "entity.skill_updated");
    }

    #[test]
    fn exit_message_must_match_the_player_and_a_recent_ping() {
        let now = Instant::now();
        let mut tracker = EventTracker::default();
        let mut join = json!({"player": 1, "name": "Ada"});
        tracker.observe(Opcode::JOIN, &mut join, now);
        let mut ping = json!({"player": 1, "tile_x": 7, "tile_y": 9, "ping_type": 0, "radius": 0});
        tracker.observe(Opcode::PMAP, &mut ping, now);

        let mut other = json!({"message_type": 128, "message": "Bob is at the exit."});
        tracker.observe(Opcode::MSGS, &mut other, now);
        assert_ne!(other["event"]["type"], "party.exit_requested");

        let message = json!({"message_type": 128, "message": "Ada is at the exit."});
        let mut recent = message.clone();
        tracker.observe(Opcode::MSGS, &mut recent, now);
        assert_eq!(recent["event"]["type"], "party.exit_requested");
        assert_eq!(recent["event"]["state"]["tile_x"], 7);

        tracker.observe(Opcode::PMAP, &mut ping, now);
        let mut late = message;
        tracker.observe(Opcode::MSGS, &mut late, now + Duration::from_secs(2));
        assert_ne!(late["event"]["type"], "party.exit_requested");
    }

    #[test]
    fn floor_reset_drops_entity_identity() {
        let t = Instant::now();
        let mut tr = EventTracker::default();
        let mut e = json!({"uid":1,"sprite":2,"x":10,"y":20});
        tr.observe(Opcode::ENTU, &mut e, t);
        let mut l = json!({"level":1,"secret_level":0,"map_seed":5,"last_entity_uid":42});
        tr.observe(Opcode::LVLC, &mut l, t);
        let mut s = json!({"uid":1,"skill":3,"value":0});
        tr.observe(Opcode::ENTS, &mut s, t);
        assert_eq!(s["event"]["type"], "entity.skill_updated");
    }
}
