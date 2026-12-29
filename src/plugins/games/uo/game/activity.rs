//! Project the decoded packet, including the Inspector's labels at that time.
use serde_json::Value;

use crate::client::{
    Activity, ActivityTransition, Packet, PacketActivity, PacketOpcode, PacketType,
};
use crate::plugins::games::uo::inspection::FIRST_ITEM;
use crate::plugins::games::uo::opcodes::Opcode;

mod messages;

mod other;

pub(super) fn is_request(op: u8) -> bool {
    Opcode::get_opcode_name(op).is_some() && !other::background(op, true)
}

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let PacketOpcode::U8(op) = packet.metadata.opcode else {
        return result;
    };
    let outgoing = packet.metadata.packet_type == PacketType::Outgoing;
    if !outgoing && matches!(op, Opcode::MOBILE_NAME | Opcode::MOBILE_STATUS) {
        if let Ok(row) = serde_json::from_str::<Value>(&packet.content.json)
            && let (Some(id), Some(name)) = (row["serial"].as_u64(), row["name"].as_str())
            && !name.eq_ignore_ascii_case("system")
        {
            result.identified = Some((id, name.to_owned()));
        }
        return result;
    }
    if other::background(op, outgoing) {
        return result;
    }
    let data = serde_json::from_str::<Value>(&packet.content.json).unwrap_or_default();
    if matches!(op, Opcode::HEALTH_BAR | Opcode::HEALTH_BAR_UPDATE) {
        health_bars(&data, &mut result.events);
    } else if outgoing && matches!(op, Opcode::VENDOR_BUY | Opcode::SELL_REPLY) {
        order(op, &data, &mut result.events);
    } else if let Some(event) = project(packet, op, outgoing, &data) {
        result.events.push(event);
    }
    result
}

struct Object {
    id: u32,
    kind: &'static str,
    label: String,
}

fn object(row: &Value, key: &str) -> Option<Object> {
    let id = u32::try_from(row[key].as_u64()?).ok()?;
    // ServUO UseReq treats a high-bit DOUBLE_CLICK as a paperdoll request.
    // Neither that value nor the 0/0xFFFFFFFF sentinels identify a participant.
    if !(1..0x8000_0000).contains(&id) {
        return None;
    }
    let mut ty = row[format!("{key}_type")].as_str();
    let mut name = row[format!("{key}_name")].as_str();
    if key == "serial" {
        ty = ty.or(row["object_type"].as_str());
        name = name
            .or(row["name"].as_str())
            .or(row["graphic_name"].as_str())
            .or(row["body_name"].as_str());
        if row["is_self"] == true {
            name = Some("You");
        }
    }
    let kind = match ty {
        Some("Human") => "Human",
        Some("Animal") => "Animal",
        Some("Monster") => "Monster",
        Some("SeaMonster") => "SeaMonster",
        Some("Equipment") => "Equipment",
        Some("Multi") => "Multi",
        Some("Damageable") => "Damageable",
        Some("Item") => "Item",
        Some("Mobile") => "Mobile",
        _ if id >= FIRST_ITEM => "Item",
        _ => "Mobile",
    };
    let label = name
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{kind} 0x{id:08X}"));
    Some(Object { id, kind, label })
}

fn event(kind: &'static str, path: &str, text: String, objects: &[&Object]) -> Activity {
    let mut event = Activity {
        kind,
        path: path.into(),
        text,
        details: &[
            ("Name", "spell_name"),
            ("Spell", "spell"),
            ("Name", "icon_name"),
            ("Icon", "icon"),
            ("Skill", "skill_name"),
            ("Action", "action_name"),
            ("Command", "command_name"),
            ("Layer", "layer_name"),
            ("Book", "spellbook"),
            ("Book name", "spellbook_name"),
            ("Name", "serial_name"),
            ("Name", "name"),
            ("Serial", "serial"),
            ("Player", "player"),
            ("Type", "object_type"),
            ("Type", "serial_type"),
            ("Graphic", "item_graphic"),
            ("Graphic name", "graphic_name"),
            ("Sound", "sound"),
            ("Sound name", "sound_name"),
            ("Body", "body_name"),
            ("Map", "map_name"),
            ("Previous X", "previous_position/x"),
            ("Previous Y", "previous_position/y"),
            ("X", "x"),
            ("Y", "y"),
            ("Z", "z"),
            ("Distance", "distance_tiles"),
            ("Animation", "kind_name"),
            ("Variant", "variant_name"),
            ("Attacker", "attacker"),
            ("Attacker name", "attacker_name"),
            ("Defender", "defender"),
            ("Defender name", "defender_name"),
            ("Amount", "amount"),
            ("Vendor", "/vendor"),
            ("Vendor name", "/vendor_name"),
            ("Item", "item"),
            ("Item name", "item_name"),
            ("Target", "target"),
            ("Target name", "target_name"),
            ("Menu", "menu"),
            ("Gump", "gump"),
            ("Choice", "index"),
        ],
        ..Default::default()
    };
    for obj in objects {
        event.participant(obj.id.into(), Some(obj.kind));
    }
    event
}

fn project(packet: &Packet, op: u8, outgoing: bool, row: &Value) -> Option<Activity> {
    let serial = || object(row, "serial");
    match op {
        Opcode::ASCII_MESSAGE
        | Opcode::UNICODE_MESSAGE
        | Opcode::LOCALIZED_MESSAGE
        | Opcode::LOCALIZED_AFFIX
        | Opcode::ASCII_SPEECH
        | Opcode::UNICODE_SPEECH
        | Opcode::CHAT_MESSAGE
        | Opcode::CHAT_COMMAND => messages::speech(op, outgoing, row),
        Opcode::LOGIN_CONFIRM
        | Opcode::MOBILE_INCOMING
        | Opcode::MOBILE_INCOMING_NEW
        | Opcode::MOBILE_MOVING
        | Opcode::MOBILE_MOVING_NEW
        | Opcode::MOBILE_UPDATE
        | Opcode::REMOVE_OBJECT => mobile(op, row),
        Opcode::MOBILE_ATTRIBUTES
        | Opcode::UPDATE_HITS
        | Opcode::UPDATE_MANA
        | Opcode::UPDATE_STAMINA => {
            let who = serial()?;
            let (kind, path, values) = if op == Opcode::MOBILE_ATTRIBUTES {
                (
                    "ATTRIBUTES",
                    "hits",
                    format!(
                        "HP {}/{} · Mana {}/{} · Stamina {}/{}",
                        row["hits"].as_u64()?,
                        row["max_hits"].as_u64()?,
                        row["mana"].as_u64()?,
                        row["max_mana"].as_u64()?,
                        row["stamina"].as_u64()?,
                        row["max_stamina"].as_u64()?
                    ),
                )
            } else {
                let kind = match op {
                    Opcode::UPDATE_HITS => "HITS",
                    Opcode::UPDATE_MANA => "MANA",
                    _ => "STAMINA",
                };
                (
                    kind,
                    "current",
                    format!("{}/{}", row["current"].as_u64()?, row["maximum"].as_u64()?),
                )
            };
            let mut change = event(kind, path, format!("{} · {values}", who.label), &[&who]);
            change.group_by("VITALS", who.id.into(), who.label, None);
            Some(change)
        }
        Opcode::SERVER_CHANGE => {
            let x = row["x"].as_u64()?;
            let y = row["y"].as_u64()?;
            let z = row["z"].as_i64()?;
            let from = &row["previous_position"];
            if from["x"] == x && from["y"] == y {
                return None;
            }
            let map = row["map_name"].as_str().unwrap_or("world");
            let mut change = event(
                "SERVER_CHANGE",
                "x",
                format!("You → {map} ({x}, {y}, {z})"),
                &[],
            );
            if let Some(player) = object(row, "player") {
                change.participant(player.id.into(), Some(player.kind));
            }
            Some(change)
        }
        Opcode::PLAY_SOUND if row["playback_mode"] == "PLAY_ONCE" => {
            // ServUO Food.Eat and BasePotion.PlayDrinkEffect share the same
            // animation. 0x54 identifies a sound and location, never a serial.
            let kind = match row["sound"].as_u64()? {
                0x3A..=0x3C => "EAT_SOUND",
                0x2D6 => "DRINK_SOUND",
                _ => return None,
            };
            let (x, y, z) = (row["x"].as_u64()?, row["y"].as_u64()?, row["z"].as_i64()?);
            let mut text = format!("({x}, {y}, {z})");
            if let Some(name) = row["sound_name"].as_str() {
                text = format!("{name} · {text}");
            }
            Some(event(kind, "sound", text, &[]))
        }
        Opcode::ANIMATION => {
            // Legacy 0x6E action numbers depend on the mobile's body.
            let who = serial()?;
            let action = row["action"].as_u64()?;
            let motion = match (who.kind, action) {
                ("Human", 34) => "Eat or drink".to_owned(),
                _ => format!("#{action}"),
            };
            Some(event(
                "ANIMATION",
                "action",
                format!("{} · {motion}", who.label),
                &[&who],
            ))
        }
        Opcode::MOBILE_ANIMATION => {
            let who = serial()?;
            // A spell or attack animation alone cannot establish a hit.
            let (path, motion) = if let Some(variant) = row["variant_name"].as_str() {
                ("animation_mode", variant)
            } else if let Some(action) = row["action_name"].as_str() {
                ("action", action)
            } else {
                ("kind", row["kind_name"].as_str()?)
            };
            let motion = if row["kind"] == 6 {
                "Eat or drink"
            } else {
                motion
            };
            let text = format!("{} · {motion}", who.label);
            let kind = if row["kind"] == 7 {
                "EMOTE"
            } else {
                "ANIMATION"
            };
            Some(event(kind, path, text, &[&who]))
        }
        Opcode::ATTACK_TARGET if row["serial"] == 0 => {
            Some(event("ATTACK_STOP", "serial", "Target cleared".into(), &[]))
        }
        Opcode::ATTACK_REQUEST | Opcode::ATTACK_ACCEPTED | Opcode::ATTACK_TARGET => {
            let target = serial()?;
            let kind = match op {
                Opcode::ATTACK_REQUEST => "ATTACK_REQUEST",
                Opcode::ATTACK_ACCEPTED => "ATTACK_OK",
                _ => "ATTACK_TARGET",
            };
            Some(event(kind, "serial", target.label.clone(), &[&target]))
        }
        Opcode::SWING => {
            let from = object(row, "attacker")?;
            let to = object(row, "defender")?;
            Some(event(
                "SWING",
                "defender",
                format!("{} → {}", from.label, to.label),
                &[&from, &to],
            ))
        }
        Opcode::DAMAGE => damage(row),
        Opcode::DEATH_ANIMATION => {
            let victim = serial()?;
            let mut death = event("DEATH", "serial", victim.label.clone(), &[&victim]);
            death.transition = ActivityTransition::Destroyed;
            if let Some(corpse) = object(row, "corpse") {
                death.participant(corpse.id.into(), Some(corpse.kind));
            }
            Some(death)
        }
        Opcode::WAR_MODE => {
            let state = match &row["enabled"] {
                v if v == true || v == 1 => "On",
                v if v == false || v == 0 => "Off",
                _ => return None,
            };
            let kind = if outgoing { "WAR_REQUEST" } else { "WAR_MODE" };
            Some(event(kind, "enabled", state.into(), &[]))
        }
        Opcode::DOUBLE_CLICK => {
            let target = serial()?;
            // A mobile can be a player, a pet or an NPC. A click is only intent.
            let kind = match (target.kind, row["item_graphic"].as_u64()) {
                // Classic potion bottle artwork. 0x0F0E is an empty bottle.
                ("Item", Some(0x0F06..=0x0F0D)) => "POTION_REQUEST",
                (
                    "Item",
                    Some(
                        0x0976
                        | 0x097B
                        | 0x09B7
                        | 0x09C9
                        | 0x09D0..=0x09D2
                        | 0x09E9
                        | 0x09EA
                        | 0x09F2
                        | 0x103B,
                    ),
                ) => "FOOD_REQUEST",
                ("Item" | "Multi" | "Damageable", _) => "USE_REQUEST",
                _ => "INTERACT",
            };
            Some(event(kind, "serial", target.label.clone(), &[&target]))
        }
        Opcode::OPEN_CONTAINER => {
            let obj = serial()?;
            // ServUO DisplayBuyList sends the vendor here with window 0x30.
            let kind = if row["gump"] == 0x30 && obj.id < FIRST_ITEM {
                "VENDOR"
            } else {
                "CONTAINER"
            };
            Some(event(kind, "serial", obj.label.clone(), &[&obj]))
        }
        Opcode::BUY_LIST | Opcode::SELL_LIST => {
            // 0x74 can identify the vendor's shop container. 0x9E names the vendor.
            let count = row["count"].as_u64()?;
            let kind = if op == Opcode::BUY_LIST {
                "BUY_LIST"
            } else {
                "SELL_LIST"
            };
            if let Some(owner) = object(row, "vendor") {
                Some(event(
                    kind,
                    "vendor",
                    format!("{} · {count} offers", owner.label),
                    &[&owner],
                ))
            } else {
                Some(event(kind, "count", format!("{count} offers"), &[]))
            }
        }
        Opcode::VENDOR_BUY => {
            // Incoming 0x3B closes the shop. It does not confirm a purchase.
            let vendor = object(row, "vendor")?;
            Some(event(
                "VENDOR_CLOSE",
                "vendor",
                vendor.label.clone(),
                &[&vendor],
            ))
        }
        Opcode::EXTENDED_COMMAND => extended(packet, outgoing, row),
        Opcode::TEXT_COMMAND => {
            let kind = match row["command"].as_u64()? {
                0x27 | 0x56 if row["spell"].is_number() => return cast(row, "arguments"),
                0x2F if row["item"].is_number() => {
                    let item = object(row, "item")?;
                    let mut request = event("SCROLL_REQUEST", "item", item.label.clone(), &[&item]);
                    if let Some(target) = object(row, "target") {
                        request.text.push_str(&format!(" → {}", target.label));
                        request.participant(target.id.into(), Some(target.kind));
                    }
                    return Some(request);
                }
                0x27 | 0x56 => "CAST_REQUEST",
                0x2F => "SCROLL_REQUEST",
                _ => return other::project(packet, op, row),
            };
            Some(event(
                kind,
                "arguments",
                row["arguments"].as_str()?.into(),
                &[],
            ))
        }
        // Dialog serials are not necessarily world object IDs.
        Opcode::DISPLAY_GUMP | Opcode::COMPRESSED_GUMP | Opcode::GUMP_RESPONSE => {
            let gump = row["gump"].as_u64()?;
            if outgoing {
                let button = row["button"].as_u64()?;
                Some(event(
                    "DIALOG_REPLY",
                    "button",
                    format!("Gump #{gump} · button {button}"),
                    &[],
                ))
            } else if let Some(result) = messages::craft_dialog(row) {
                Some(result)
            } else {
                Some(event("DIALOG", "gump", format!("Gump #{gump}"), &[]))
            }
        }
        Opcode::OPEN_MENU => Some(event(
            "MENU",
            "question",
            row["question"].as_str()?.into(),
            &[],
        )),
        Opcode::MENU_RESPONSE => {
            let index = row["index"].as_u64()?;
            Some(event(
                "MENU_CHOICE",
                "index",
                format!("Option #{index}"),
                &[],
            ))
        }
        _ => other::project(packet, op, row),
    }
}

fn mobile(op: u8, row: &Value) -> Option<Activity> {
    // Modern 0x78 carries the mobile and its equipment in separate subtrees.
    let (row, prefix) = match row.get("mobile") {
        Some(mobile) => (mobile, "mobile/"),
        None => (row, ""),
    };
    let who = object(row, "serial")?;
    let (kind, transition) = if op == Opcode::LOGIN_CONFIRM {
        ("ENTER_WORLD", ActivityTransition::Appeared)
    } else if row["entered_view"] == true {
        ("APPEARED", ActivityTransition::Appeared)
    } else if row["left_view"] == true {
        ("LEFT_VIEW", ActivityTransition::LeftView)
    } else {
        let (kind, field, text) = if let Some(from) = row.get("previous_position") {
            let axis = ["x", "y", "z"].into_iter().find(|&k| row[k] != from[k])?;
            let kind = if row["running"] == true {
                "RUN"
            } else {
                "MOVE"
            };
            let (x, y, z) = (row["x"].as_u64()?, row["y"].as_u64()?, row["z"].as_i64()?);
            // ServUO SetLocation sends 0x20 to the mover and a full 0x78
            // to nearby observers. Neither identifies the cause of the move.
            if matches!(
                op,
                Opcode::MOBILE_UPDATE | Opcode::MOBILE_INCOMING | Opcode::MOBILE_INCOMING_NEW
            ) && let (Some(px), Some(py)) = (from["x"].as_u64(), from["y"].as_u64())
                && (x.abs_diff(px) > 1 || y.abs_diff(py) > 1)
            {
                let text = format!("{} · ({px}, {py}) → ({x}, {y}, {z})", who.label);
                return Some(event(
                    "RELOCATED",
                    &format!("{prefix}{axis}"),
                    text,
                    &[&who],
                ));
            }
            let direction = row["direction"].as_str().unwrap_or_default();
            (
                kind,
                axis,
                format!("{} · ({x}, {y}, {z}) {direction}", who.label),
            )
        } else {
            let (old, new) = (
                row["previous_direction"].as_str()?,
                row["direction"].as_str()?,
            );
            (
                "TURN",
                "direction",
                format!("{} · {old} → {new}", who.label),
            )
        };
        let mut change = event(kind, &format!("{prefix}{field}"), text, &[&who]);
        let position = match (row["x"].as_u64(), row["y"].as_u64(), row["z"].as_i64()) {
            (Some(x), Some(y), Some(z)) => Some(format!("({x}, {y}, {z})")),
            _ => None,
        };
        change.group_by("MOVEMENT", who.id.into(), who.label, position);
        return Some(change);
    };
    let mut text = row["name"].as_str().unwrap_or(&who.label).to_owned();
    if let (Some(x), Some(y)) = (row["x"].as_u64(), row["y"].as_u64()) {
        text.push_str(&format!(" · ({x}, {y})"));
    }
    let mut change = event(kind, &format!("{prefix}serial"), text, &[&who]);
    change.transition = transition;
    if kind == "APPEARED" && row["name"].as_str().is_none_or(str::is_empty) {
        change.awaiting_name = Some(who.id.into());
    }
    Some(change)
}

fn health_bars(row: &Value, events: &mut Vec<Activity>) {
    let (Some(who), Some(bars)) = (object(row, "serial"), row["bars"].as_array()) else {
        return;
    };
    for (i, bar) in bars.iter().enumerate() {
        let Some(value) = bar.get("value") else {
            continue;
        };
        let name = match bar["kind"].as_u64() {
            Some(1) => "Poison".to_owned(),
            Some(2) => "Yellow bar".to_owned(),
            Some(id) => format!("Bar #{id}"),
            None => continue,
        };
        let text = format!("{} · {name} {value}", who.label);
        let mut entry = event("HEALTH_BAR", &format!("bars/{i}/value"), text, &[&who]);
        entry.group_by("HEALTH_BAR", who.id.into(), who.label.clone(), None);
        events.push(entry);
    }
}

fn damage(row: &Value) -> Option<Activity> {
    let target = object(row, "serial")?;
    let amount = row["amount"].as_u64()?;
    let mut damage = event(
        "DAMAGE",
        "amount",
        format!("{amount} → {}", target.label),
        &[&target],
    );
    damage.group_by("DAMAGE", target.id.into(), target.label, None);
    Some(damage)
}

fn cast(row: &Value, path: &str) -> Option<Activity> {
    let spell = row["spell"].as_u64()?;
    let name = row["spell_name"].as_str().unwrap_or("Spell");
    let mut cast = event("CAST_REQUEST", path, format!("{name} #{spell}"), &[]);
    if let Some(target) = object(row, "target") {
        cast.text.push_str(&format!(" → {}", target.label));
        cast.participant(target.id.into(), Some(target.kind));
    }
    if let Some(book) = object(row, "spellbook") {
        cast.text.push_str(&format!(" · {}", book.label));
        cast.participant(book.id.into(), Some(book.kind));
    }
    Some(cast)
}

fn extended(packet: &Packet, outgoing: bool, row: &Value) -> Option<Activity> {
    match (outgoing, row["command"].as_u64()?) {
        (_, 0x06) if matches!(row["action"].as_u64(), Some(3 | 4)) => {
            messages::party(outgoing, row)
        }
        (false, 0x08) if row["map_changed"] == true => {
            let id = row["map"].as_u64()?;
            let name = row["map_name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Map #{id}"));
            Some(event("MAP", "map", name, &[]))
        }
        (false, 0x22) => damage(row),
        (false, 0x14) | (true, 0x13) | (true, 0x15) => {
            let obj = object(row, "serial")?;
            if let Some(index) = row["index"].as_u64() {
                Some(event(
                    "MENU_CHOICE",
                    "index",
                    format!("{} · option #{index}", obj.label),
                    &[&obj],
                ))
            } else {
                let kind = if outgoing {
                    "MENU_REQUEST"
                } else {
                    "CONTEXT_MENU"
                };
                Some(event(kind, "serial", obj.label.clone(), &[&obj]))
            }
        }
        (true, 0x2C) => {
            let item = object(row, "item")?;
            let target = object(row, "target")?;
            Some(event(
                "USE_REQUEST",
                "item",
                format!("{} → {}", item.label, target.label),
                &[&item, &target],
            ))
        }
        (true, 0x1C | 0x2D) => cast(row, "spell"),
        (false, 0x31) => {
            let seconds = row["duration_seconds"].as_u64()?;
            Some(event(
                "BANDAGE",
                "duration_seconds",
                format!("{seconds} s"),
                &[],
            ))
        }
        _ => other::project(packet, Opcode::EXTENDED_COMMAND, row),
    }
}

fn order(op: u8, row: &Value, events: &mut Vec<Activity>) {
    let Some(vendor) = object(row, "vendor") else {
        return;
    };
    let Some(items) = row["items"].as_array() else {
        return;
    };
    let kind = if op == Opcode::VENDOR_BUY {
        "BUY_REQUEST"
    } else {
        "SELL_REQUEST"
    };
    for (index, row) in items.iter().enumerate() {
        let (Some(item), Some(amount)) = (object(row, "serial"), row["amount"].as_u64()) else {
            continue;
        };
        events.push(event(
            kind,
            &format!("items/{index}/serial"),
            format!("{} × {amount} · {}", item.label, vendor.label),
            &[&vendor, &item],
        ));
    }
}
