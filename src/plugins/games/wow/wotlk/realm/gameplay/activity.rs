//! Decode only the messages that have an Activity projection. In particular,
//! never parse a whole object update just to look for changes in health.
use serde_json::Value;

use super::combat;
use crate::client::{
    Activity, ActivityTransition, Packet, PacketActivity, PacketOpcode, PacketType,
};
use crate::plugins::games::wow::wotlk::opcodes::Opcode;

mod items;
mod movement;
mod other;
mod social;
mod updates;
pub(super) use movement::action as player_action;

pub fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    if matches!(
        packet.metadata.opcode,
        PacketOpcode::U16(Opcode::SMSG_NAME_QUERY_RESPONSE)
    ) && packet.metadata.packet_type == PacketType::Incoming
    {
        if let Ok(row) = serde_json::from_str::<Value>(&packet.content.json)
            && row["name_unknown"] == 0
            && let (Some(id), Some(name)) = (row["guid"].as_u64(), row["name"].as_str())
        {
            result.identified = Some((id, name.to_owned()));
        }
        return result;
    }
    project(packet, &mut result.events);
    result
}

fn project(packet: &Packet, events: &mut Vec<Activity>) -> Option<()> {
    let read = || serde_json::from_str::<Value>(&packet.content.json).ok();
    let event = match (&packet.metadata.opcode, packet.metadata.packet_type) {
        (PacketOpcode::U16(op), PacketType::Incoming) => match *op {
            Opcode::SMSG_UPDATE_OBJECT | Opcode::SMSG_COMPRESSED_UPDATE_OBJECT => {
                // Skip large update batches with no player visibility changes.
                if !packet.content.json.contains("\"player_changes\"") {
                    return None;
                }
                let row = read()?;
                for path in row["player_changes"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                {
                    let id = row.pointer(&format!("/{path}"))?.as_u64()?;
                    events.push(visibility(&row, id, path, path.ends_with("/guid")));
                }
                return Some(());
            }
            Opcode::SMSG_DESTROY_OBJECT => {
                let row = read()?;
                (row["left_view"] == true).then_some(())?;
                visibility(&row, row["guid"].as_u64()?, "guid", false)
            }
            Opcode::SMSG_MONSTER_MOVE | Opcode::SMSG_MONSTER_MOVE_TRANSPORT => {
                movement::monster(&read()?)?
            }
            Opcode::SMSG_NEW_WORLD => movement::transfer(&read()?)?,
            Opcode::SMSG_SUMMON_REQUEST => movement::summon(&read()?, false)?,
            Opcode::SMSG_ACHIEVEMENT_EARNED => {
                let row = read()?;
                let id = row["player_guid"].as_u64()?;
                let achievement = named(&row, "achievement_id", "achievement_name")?;
                event(
                    "ACHIEVEMENT",
                    "achievement_id",
                    format!("{achievement} · {}", label(&row, id)),
                    &[id],
                )
            }
            Opcode::SMSG_MESSAGECHAT | Opcode::SMSG_EMOTE | Opcode::SMSG_TEXT_EMOTE => {
                social::project(*op, &read()?)?
            }
            Opcode::SMSG_ITEM_PUSH_RESULT => items::creation(&read()?)?,
            Opcode::SMSG_ENCHANTMENTLOG => items::enchant(&read()?)?,
            Opcode::SMSG_SPELLLOGEXECUTE => return items::execute(&read()?, events),
            Opcode::SMSG_ATTACKSTART
            | Opcode::SMSG_ATTACKSTOP
            | Opcode::SMSG_ATTACKERSTATEUPDATE => melee(*op, &read()?)?,
            Opcode::SMSG_SPELLNONMELEEDAMAGELOG | Opcode::SMSG_SPELLHEALLOG => {
                spell_log(*op, &read()?)?
            }
            Opcode::SMSG_SPELL_START | Opcode::SMSG_SPELL_GO => return cast(*op, &read()?, events),
            Opcode::SMSG_SPELLLOGMISS => {
                let row = read()?;
                return misses(&row, "misses", row["caster_guid"].as_u64()?, 0, events);
            }
            Opcode::SMSG_PERIODICAURALOG => return periodic(&read()?, events),
            Opcode::SMSG_AURA_UPDATE | Opcode::SMSG_AURA_UPDATE_ALL => {
                return updates::auras(*op, &read()?, events);
            }
            Opcode::SMSG_POWER_UPDATE | Opcode::SMSG_SPELLENERGIZELOG => {
                updates::power(*op, &read()?)?
            }
            Opcode::SMSG_SPELL_FAILURE | Opcode::SMSG_CAST_RESULT => failure(*op, &read()?)?,
            Opcode::SMSG_GOSSIP_MESSAGE
            | Opcode::SMSG_LIST_INVENTORY
            | Opcode::SMSG_QUESTGIVER_QUEST_LIST => menu(*op, &read()?)?,
            op => match player_action(op) {
                Some(action) => movement::player(action, &read()?)?,
                None => other::project(packet, op.into())?,
            },
        },
        (PacketOpcode::U32(op), PacketType::Outgoing)
            if super::requests::decoder(*op).is_some() =>
        {
            request(*op, &read()?)?
        }
        (PacketOpcode::U32(op), PacketType::Outgoing) => other::project(packet, *op)?,
        _ => return None,
    };
    events.push(event);
    Some(())
}

fn visibility(row: &Value, id: u64, path: &str, appeared: bool) -> Activity {
    let (kind, transition) = if appeared {
        ("APPEARED", ActivityTransition::Appeared)
    } else {
        // A destroy packet does not establish that the player died or logged out.
        ("LEFT_VIEW", ActivityTransition::LeftView)
    };
    let mut name = label(row, id);
    if let Some(parent) = path.strip_suffix("/guid")
        && let Some(block) = row.pointer(&format!("/{parent}"))
        && let Some(position) =
            movement::point(&block["movement"]["movement_info"]["location"]["point"])
    {
        name.push_str(&format!(" · {position}"));
    }
    let mut entry = event(kind, path, name, &[id]);
    entry.transition = transition;
    if appeared && row["object_names"].get(id.to_string()).is_none() {
        entry.awaiting_name = Some(id);
    }
    entry.object_types = std::borrow::Cow::Borrowed(&["Player"]);
    entry.details = &[
        ("Player", "guid"),
        ("X", "movement/movement_info/location/point/x"),
        ("Y", "movement/movement_info/location/point/y"),
        ("Z", "movement/movement_info/location/point/z"),
    ];
    entry
}

// WotLK uses the high GUID bits for the object class. CMaNGOS uses 0x470
// for items and 0x000 for players. Other 3.3.5 servers also use 0x400/0x070.
fn kind(id: u64) -> Option<&'static str> {
    match id >> 52 {
        0x000 | 0x070 => Some("Player"),
        0x400 | 0x470 => Some("Item"),
        0x1FC | 0xF11 | 0xF12 | 0xF51 | 0xF52 => Some("GameObject"),
        0xF13 | 0xF15 | 0xF53 | 0xF55 => Some("NPC"),
        0xF14 | 0xF54 => Some("Pet"),
        0xF10 => Some("DynamicObject"),
        0xF50 => Some("Corpse"),
        _ => None,
    }
}

fn label(row: &Value, id: u64) -> String {
    if let Some(labels) = row["object_names"].as_object()
        && let Some(name) = labels.get(&id.to_string()).and_then(Value::as_str)
    {
        return name.to_owned();
    }
    match kind(id) {
        _ if id == 0 => "—".into(),
        Some(k @ ("Player" | "Item")) => format!("{k} #{}", id as u32),
        Some(k) => format!("{k} #{}", id & 0xFF_FFFF),
        None => format!("0x{id:X}"),
    }
}

fn named(row: &Value, id: &str, name: &str) -> Option<String> {
    let id = row[id].as_u64()?;
    Some(match row[name].as_str().filter(|s| !s.is_empty()) {
        Some(name) => format!("{name} #{id}"),
        None => format!("#{id}"),
    })
}

fn spell_label(row: &Value) -> Option<String> {
    named(row, "spell_id", "spell_name")
}

fn event(kind: &'static str, path: &str, text: String, ids: &[u64]) -> Activity {
    let mut event = Activity {
        kind,
        text,
        path: path.into(),
        details: &[
            ("Name", "/spell_name"),
            ("Spell", "/spell_id"),
            ("Duration (ms)", "duration_ms"),
            ("Name", "zone_name"),
            ("Zone", "zone_id"),
            ("Name", "achievement_name"),
            ("Achievement", "achievement_id"),
            ("Item name", "item_name"),
            ("Entry", "item_entry"),
            ("Enchant name", "enchantment_name"),
            ("Enchantment", "enchantment_id"),
            ("Interrupted", "interrupted_spell_name"),
            ("Other spell", "interrupted_spell_id"),
            ("Source", "source_guid"),
            ("Player", "player_guid"),
            ("Sender", "sender_guid"),
            ("Channel", "message_type"),
            ("Language", "language_name"),
            ("Language ID", "language"),
            ("Actor", "guid"),
            ("Cast source", "cast_item_guid"),
            ("Attacker", "attacker_guid"),
            ("Caster", "/caster_guid"),
            ("Target", "target_guid"),
            ("Target", "targets/unit_target"),
            ("Game object", "targets/gameobject_target"),
            ("Corpse", "targets/corpse_target"),
            ("Pet", "targets/minipet_target"),
            ("Target item", "targets/item_target"),
            ("Hits", "spell_go_targets/hit_guids"),
            ("Item", "item_guid"),
            ("Created", "created"),
            ("Count", "count"),
            ("Vendor", "vendor_guid"),
            ("Miss", "miss_condition"),
            ("Reflection", "reflect_result"),
            ("Amount", "amount"),
            ("Critical", "critical"),
            ("Overheal", "overheal"),
            ("Overkill", "overkill"),
            ("Blocked", "blocked"),
            ("Menu", "menu_id"),
            ("Options", "option_count"),
            ("Quests", "quest_count"),
            ("Bag", "bag"),
            ("Slot", "slot"),
        ],
        ..Default::default()
    };
    for &id in ids {
        participant(&mut event, id);
    }
    event
}

fn participant(event: &mut Activity, id: u64) {
    if id != 0 {
        event.participant(id, kind(id));
    }
}

fn melee(op: u16, row: &Value) -> Option<Activity> {
    let attacker = row["attacker_guid"].as_u64()?;
    let target = row["target_guid"].as_u64()?;
    let mut pair = format!("{} → {}", label(row, attacker), label(row, target));
    if row.get("spell_name").is_some() {
        pair = format!("{} · {pair}", spell_label(row)?);
    }
    let (kind, path, text) = match op {
        Opcode::SMSG_ATTACKSTART => ("ATTACK_START", "target_guid", pair),
        Opcode::SMSG_ATTACKSTOP => ("ATTACK_STOP", "target_guid", pair),
        _ => {
            let flags = row["hit_info"].as_u64()? as u32;
            match row["target_state"].as_str()? {
                _ if flags & combat::MISS != 0 => ("MISS", "hit_info", pair),
                "DODGE" => ("DODGE", "target_state", pair),
                "PARRY" => ("PARRY", "target_state", pair),
                "EVADE" => ("EVADE", "target_state", pair),
                "IMMUNE" => ("IMMUNE", "target_state", pair),
                "DEFLECT" => ("DEFLECT", "target_state", pair),
                _ => {
                    let damage = row["damage"].as_u64()?;
                    let kind = if flags & combat::CRITICAL != 0 {
                        "CRIT"
                    } else {
                        "SWING"
                    };
                    (kind, "damage", format!("{damage} · {pair}"))
                }
            }
        }
    };
    let mut entry = event(kind, path, text, &[attacker, target]);
    if op == Opcode::SMSG_ATTACKERSTATEUPDATE {
        entry.group_by("MELEE", attacker, label(row, attacker), None);
    }
    Some(entry)
}

fn spell_log(op: u16, row: &Value) -> Option<Activity> {
    let caster = row["caster_guid"].as_u64()?;
    let target = row["target_guid"].as_u64()?;
    let spell = spell_label(row)?;
    // The existing heal decoder calls the amount "damage" too.
    let amount = row["damage"].as_u64()?;
    let kind = if op == Opcode::SMSG_SPELLHEALLOG {
        "HEAL"
    } else {
        "SPELL_DAMAGE"
    };
    let mut entry = event(
        kind,
        "damage",
        format!(
            "{amount} · {spell} · {} → {}",
            label(row, caster),
            label(row, target)
        ),
        &[caster, target],
    );
    entry.group_by(kind, caster, label(row, caster), None);
    Some(entry)
}

fn targets(event: &mut Activity, row: &Value) {
    let targets = &row["targets"];
    for field in [
        "unit_target",
        "gameobject_target",
        "corpse_target",
        "minipet_target",
        "item_target",
    ] {
        if let Some(id) = targets[field].as_u64().filter(|&id| id != 0) {
            event.text.push_str(&format!(" → {}", label(row, id)));
            participant(event, id);
        }
    }
}

fn cast(op: u16, row: &Value, events: &mut Vec<Activity>) -> Option<()> {
    let start = op == Opcode::SMSG_SPELL_START;
    let field = if start {
        "cast_item_guid"
    } else {
        "source_guid"
    };
    let source = row[field].as_u64()?;
    let caster = row["caster_guid"].as_u64()?;
    let actor = if caster == 0 { source } else { caster };
    // HIDDEN_COMBATLOG is not evidence of a deliberate cast. Keep the two
    // stages identifiable without mixing them with item use or visible casts.
    let hidden = row["cast_flags"]
        .as_str()
        .is_some_and(|flags| flags.split('|').any(|flag| flag == "HIDDEN_COMBATLOG"));
    let mut entry = launch(row, field, start, source, actor)?;
    if hidden && kind(source) != Some("Item") {
        entry.kind = if start { "HIDDEN_START" } else { "HIDDEN_GO" };
        entry.group_by("HIDDEN_SPELL", actor, label(row, actor), None);
    }
    events.push(entry);
    if !start {
        misses(row, "spell_go_targets/misses", actor, source, events)?;
    }
    Some(())
}

fn launch(row: &Value, field: &str, start: bool, source: u64, actor: u64) -> Option<Activity> {
    let spell = row["spell_id"].as_u64()?;
    // The first GUID can be a caster or a game object too. A distinct GUID
    // alone does not establish that the spell came from an item.
    let item = kind(source) == Some("Item");
    let (kind, path) = match (start, item) {
        (true, false) => ("SPELL_START", "spell_id"),
        (false, false) => ("SPELL_GO", "spell_id"),
        (true, true) => ("ITEM_CAST", field),
        (false, true) => (items::use_kind(spell), field),
    };
    let mut text = format!("{} · {}", spell_label(row)?, label(row, actor));
    if item && actor != source {
        text.push_str(&format!(" · {}", label(row, source)));
    }
    let mut launch = event(kind, path, text, &[source, actor]);
    let go = &row["spell_go_targets"];
    if let Some(hits) = go["hit_guids"].as_array() {
        for id in hits.iter().filter_map(Value::as_u64) {
            participant(&mut launch, id);
        }
        match hits.as_slice() {
            [id] => launch
                .text
                .push_str(&format!(" → {}", label(row, id.as_u64()?))),
            [] => {}
            _ => launch.text.push_str(&format!(" → {} targets", hits.len())),
        }
    }
    if start || (go["hit_count"] == 0 && go["miss_count"] == 0) {
        targets(&mut launch, row);
    }
    Some(launch)
}

fn misses(
    row: &Value,
    path: &str,
    actor: u64,
    source: u64,
    events: &mut Vec<Activity>,
) -> Option<()> {
    let spell = spell_label(row)?;
    for (i, miss) in row
        .pointer(&format!("/{path}"))?
        .as_array()?
        .iter()
        .enumerate()
    {
        let target = miss["target_guid"].as_u64()?;
        let reason = miss["miss_condition"].as_str()?;
        events.push(event(
            "SPELL_MISS",
            &format!("{path}/{i}/miss_condition"),
            format!(
                "{reason} · {spell} · {} → {}",
                label(row, actor),
                label(row, target)
            ),
            &[source, actor, target],
        ));
    }
    Some(())
}

fn periodic(row: &Value, events: &mut Vec<Activity>) -> Option<()> {
    let caster = row["caster_guid"].as_u64()?;
    let spell = spell_label(row)?;
    let target = row["target_guid"].as_u64()?;
    for (i, tick) in row["effects"].as_array()?.iter().enumerate() {
        let kind = match tick["aura_type"].as_u64()? as u32 {
            combat::DAMAGE | combat::DAMAGE_PERCENT => "PERIODIC_DMG",
            combat::HEAL | combat::REGEN_HEALTH => "PERIODIC_HEAL",
            combat::MANA_LEECH => "POWER_LEECH",
            _ if tick["power_type"].is_number() => "PERIODIC_POWER",
            _ => continue,
        };
        let amount = tick["amount"].as_u64()?;
        let unit = updates::power_name(tick)
            .map(|name| format!(" {name}"))
            .unwrap_or_default();
        let mut entry = event(
            kind,
            &format!("effects/{i}/amount"),
            format!(
                "{amount}{unit} · {spell} · {} → {}",
                label(row, caster),
                label(row, target)
            ),
            &[caster, target],
        );
        entry.group_by("PERIODIC", target, label(row, target), None);
        events.push(entry);
    }
    Some(())
}

fn failure(op: u16, row: &Value) -> Option<Activity> {
    let spell = spell_label(row)?;
    let (kind, field) = if op == Opcode::SMSG_SPELL_FAILURE {
        ("SPELL_FAILURE", "reason")
    } else {
        ("CAST_RESULT", "result")
    };
    let result = row[field].as_u64()?;
    Some(event(
        kind,
        field,
        format!("{spell} · code {result}"),
        &[row["caster_guid"].as_u64().unwrap_or_default()],
    ))
}

fn menu(op: u16, row: &Value) -> Option<Activity> {
    if op == Opcode::SMSG_LIST_INVENTORY {
        let vendor = row["vendor_guid"].as_u64()?;
        let count = row["item_count"].as_u64()?;
        return Some(event(
            "VENDOR",
            "vendor_guid",
            format!("{} · {count} items", label(row, vendor)),
            &[vendor],
        ));
    }
    let source = row["source_guid"].as_u64()?;
    if op == Opcode::SMSG_QUESTGIVER_QUEST_LIST {
        let count = row["quest_count"].as_u64()?;
        return Some(event(
            "QUEST_LIST",
            "source_guid",
            format!("{} · {count} quests", label(row, source)),
            &[source],
        ));
    }
    let menu = row["menu_id"].as_u64()?;
    Some(event(
        "GOSSIP",
        "source_guid",
        format!("{} · menu #{menu}", label(row, source)),
        &[source],
    ))
}

fn request(op: u32, row: &Value) -> Option<Activity> {
    if op == Opcode::CMSG_SUMMON_RESPONSE {
        return movement::summon(row, true);
    }
    if matches!(
        op,
        Opcode::CMSG_MESSAGECHAT | Opcode::CMSG_TEXT_EMOTE | Opcode::CMSG_EMOTE
    ) {
        return social::request(op, row);
    }
    if matches!(op, Opcode::CMSG_USE_ITEM | Opcode::CMSG_CAST_SPELL) {
        let spell = row["spell_id"].as_u64()?;
        let mut action = if op == Opcode::CMSG_USE_ITEM {
            let item = row["item_guid"].as_u64()?;
            event(
                match items::use_kind(spell) {
                    "EAT" => "FOOD_REQUEST",
                    "DRINK" => "DRINK_REQUEST",
                    "POTION" => "POTION_REQUEST",
                    _ => "USE_REQUEST",
                },
                "item_guid",
                format!("{} · {}", label(row, item), spell_label(row)?),
                &[item],
            )
        } else {
            event("CAST_REQUEST", "spell_id", spell_label(row)?, &[])
        };
        targets(&mut action, row);
        return Some(action);
    }
    let target = row["target_guid"].as_u64()?;
    let name = label(row, target);
    let (kind, field, text) = match op {
        Opcode::CMSG_ATTACKSWING => ("ATTACK_REQUEST", "target_guid", name),
        Opcode::CMSG_LIST_INVENTORY => ("VENDOR_REQUEST", "target_guid", name),
        Opcode::CMSG_GOSSIP_SELECT_OPTION => {
            let index = row["option_index"].as_u64()?;
            (
                "MENU_CHOICE",
                "option_index",
                format!("{name} · option #{index}"),
            )
        }
        _ => ("TALK_REQUEST", "target_guid", name),
    };
    Some(event(kind, field, text, &[target]))
}
