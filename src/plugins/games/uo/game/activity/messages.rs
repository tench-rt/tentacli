use super::{Activity, Opcode, Value, event, object};

fn message(kind: &'static str, field: &str, from: &str, row: &Value) -> Option<Activity> {
    let text = row[field].as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    let mut entry = event(kind, field, format!("{from} · {text}"), &[]);
    if let Some(who) = object(row, "serial") {
        entry.participant(who.id.into(), Some(who.kind));
    }
    Some(entry)
}

pub(super) fn party(outgoing: bool, row: &Value) -> Option<Activity> {
    let who = object(row, "serial");
    let from = if outgoing {
        "You"
    } else {
        &who.as_ref()?.label
    };
    let channel = if row["action"] == 3 {
        "Private"
    } else {
        "Party"
    };
    message("CHAT", "text", &format!("[{channel}] {from}"), row)
}

pub(super) fn speech(op: u8, outgoing: bool, row: &Value) -> Option<Activity> {
    match op {
        // Only chat text belongs here. Channel management may contain passwords.
        Opcode::CHAT_COMMAND => {
            return match row["command"].as_u64()? {
                0x61 => message("CHAT", "arguments", "[Channel] You", row),
                0x65 => message("CHAT", "arguments", "[Private] You", row),
                0x7A => message("EMOTE", "arguments", "[Channel] You", row),
                _ => None,
            };
        }
        Opcode::CHAT_MESSAGE => {
            let channel = match row["command"].as_u64()? {
                0x25 => "Channel",
                0x26 => "Emote",
                0x27 => "Private",
                _ => return None,
            };
            let kind = if channel == "Emote" { "EMOTE" } else { "CHAT" };
            let name = row["username"].as_str()?;
            return message(kind, "message", &format!("[{channel}] {name}"), row);
        }
        _ => {}
    }
    if let Some(id) = row["localized_text_id"].as_u64()
        && let Some((kind, result)) = outcome(id)
    {
        return Some(event(kind, "localized_text_id", result.into(), &[]));
    }
    // The top bits of an outgoing 0xAD select keyword encoding.
    let ty = row["message_type"].as_u64()? & 0x3F;
    if !outgoing && ty == 10 {
        // Words of power identify a cast attempt. They cannot establish a hit.
        let speaker = object(row, "serial")?;
        if speaker.id >= super::FIRST_ITEM {
            return None;
        }
        let words = row["text"].as_str()?.trim();
        if words.is_empty() {
            return None;
        }
        let spell = match (row["spell_name"].as_str(), row["spell"].as_u64()) {
            (Some(name), Some(id)) => format!("{name} #{id}"),
            _ => words.to_string(),
        };
        let mut cast = event(
            "SPELL_WORDS",
            "text",
            format!("{spell} · {}", speaker.label),
            &[&speaker],
        );
        cast.details = &[
            ("Name", "spell_name"),
            ("Spell", "spell"),
            ("Words", "text"),
            ("Caster", "name"),
            ("Serial", "serial"),
        ];
        return Some(cast);
    }
    let channel = match ty {
        0 => "Say",
        2 => "Emote",
        8 => "Whisper",
        9 => "Yell",
        13 => "Guild",
        14 => "Alliance",
        _ => return None,
    };
    let who = object(row, "serial");
    let from = if outgoing {
        "You"
    } else {
        let speaker = who.as_ref()?;
        if speaker.id >= super::FIRST_ITEM {
            return None;
        }
        &speaker.label
    };
    let kind = if ty == 2 { "EMOTE" } else { "CHAT" };
    if row.get("text").is_none() {
        // Localized speech is still identifiable without the client's Cliloc files.
        let id = row["localized_text_id"].as_u64()?;
        return Some(event(
            kind,
            "localized_text_id",
            format!("[{channel}] {from} · #{id}"),
            &[who.as_ref()?],
        ));
    }
    message(kind, "text", &format!("[{channel}] {from}"), row)
}

// Standard Cliloc result IDs also occur in the notice area of a crafting gump.
// The same menu contains unrelated help and recipe labels.
fn outcome(id: u64) -> Option<(&'static str, &'static str)> {
    Some(match id {
        1044154 | 500442 | 500638..=500640 | 502768..=502769 | 502786..=502787 => {
            ("CRAFT", "Item created")
        }
        1044155 => ("CRAFT", "Exceptional item created"),
        1044156 => ("CRAFT", "Exceptional item created with maker's mark"),
        500282 | 500316 | 1048136 => ("CRAFT", "Potion created"),
        1044157 => ("CRAFT_FAIL", "No materials lost"),
        1044043 => ("CRAFT_FAIL", "Materials lost"),
        500287 => ("CRAFT_FAIL", "Potion failed"),
        500868..=500872 | 1116285 => ("EAT", "Food consumed"),
        _ => return None,
    })
}

pub(super) fn craft_dialog(row: &Value) -> Option<Activity> {
    let mut menu = None;
    for command in row["layout"].as_str()?.split('{').skip(1) {
        let mut fields = command.split('}').next()?.split_whitespace();
        let name = fields.next().unwrap_or_default();
        // xmfhtmlgump[colors] places the Cliloc ID after x/y/width/height.
        let index = if name.eq_ignore_ascii_case("xmfhtmlgump")
            || name.eq_ignore_ascii_case("xmfhtmlgumpcolor")
        {
            4
        } else if name.eq_ignore_ascii_case("xmfhtmltok") {
            7
        } else {
            continue;
        };
        let Some(id) = fields.nth(index).and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        if let Some((kind @ ("CRAFT" | "CRAFT_FAIL"), text)) = outcome(id) {
            return Some(event(kind, "layout", text.into(), &[]));
        }
        if let 1044001..=1044009 = id {
            menu = Some(
                [
                    "Alchemy",
                    "Blacksmithing",
                    "Cooking",
                    "Carpentry",
                    "Tailoring",
                    "Bowcraft and Fletching",
                    "Tinkering",
                    "Cartography",
                    "Inscription",
                ][(id - 1044001) as usize],
            );
        }
    }
    menu.map(|name| event("CRAFT_MENU", "layout", name.into(), &[]))
}
