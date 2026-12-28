use super::{Activity, Opcode, Value, event, label};

pub(super) fn request(op: u32, row: &Value) -> Option<Activity> {
    if op == Opcode::CMSG_MESSAGECHAT {
        let channel = match row["message_type"].as_u64()? {
            1 => "Say",
            2 => "Party",
            3 => "Raid",
            4 => "Guild",
            5 => "Officer",
            6 => "Yell",
            7 | 17 => row["recipient_or_channel"].as_str()?,
            10 => "Emote",
            40 => "Raid warning",
            44 => "Battleground",
            _ => return None,
        };
        let message = row["message"].as_str()?.trim();
        let kind = if row["message_type"] == 10 {
            "EMOTE"
        } else {
            "CHAT"
        };
        return (!message.is_empty() && row["language"] != u32::MAX)
            .then(|| event(kind, "message", format!("[{channel}] You · {message}"), &[]));
    }
    let path = if op == Opcode::CMSG_EMOTE {
        "emote_id"
    } else {
        "text_emote"
    };
    let action = row[path]
        .as_str()
        .filter(|a| !matches!(*a, "NONE" | "UNKNOWN"))?;
    let target = row["target_guid"].as_u64().unwrap_or_default();
    let mut text = format!("You · {action}");
    if target != 0 {
        text.push_str(&format!(" → {}", label(row, target)));
    }
    Some(event("EMOTE", path, text, &[target]))
}

pub(super) fn project(op: u16, row: &Value) -> Option<Activity> {
    if op != Opcode::SMSG_MESSAGECHAT {
        let id = row["guid"].as_u64().filter(|&id| id != 0)?;
        let path = if op == Opcode::SMSG_EMOTE {
            "emote_id"
        } else {
            "text_emote"
        };
        let action = row[path]
            .as_str()
            .filter(|a| !matches!(*a, "NONE" | "UNKNOWN"))?;
        let mut text = format!("{} · {action}", label(row, id));
        if let Some(target) = row["target_name"].as_str().filter(|s| !s.is_empty()) {
            text.push_str(&format!(" → {target}"));
        }
        return Some(event("EMOTE", path, text, &[id]));
    }
    // Addon traffic uses the same group and whisper channels as human speech.
    if row["language"] == u32::MAX {
        return None;
    }
    let channel = row["message_type"].as_str()?;
    if channel == "SYSTEM" {
        return transfer_notice(row);
    }
    let kind = match channel {
        "EMOTE" | "TEXT_EMOTE" | "MONSTER_EMOTE" | "RAID_BOSS_EMOTE" => "EMOTE",
        "SAY"
        | "MONSTER_SAY"
        | "YELL"
        | "MONSTER_YELL"
        | "WHISPER"
        | "WHISPER_FOREIGN"
        | "WHISPER_INFORM"
        | "MONSTER_WHISPER"
        | "RAID_BOSS_WHISPER"
        | "PARTY"
        | "PARTY_LEADER"
        | "MONSTER_PARTY"
        | "GUILD"
        | "OFFICER"
        | "CHANNEL"
        | "RAID"
        | "RAID_LEADER"
        | "RAID_WARNING"
        | "BATTLEGROUND"
        | "BATTLEGROUND_LEADER"
        | "BATTLE_NET" => "CHAT",
        _ => return None,
    };
    let message = row["message"].as_str()?.trim();
    if message.is_empty() {
        return None;
    }
    let sender = row["sender_guid"].as_u64()?;
    let target = row["target_guid"].as_u64()?;
    let name = row["sender_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| label(row, sender));
    let channel = row["channel_name"].as_str().unwrap_or(channel);
    let text = format!("[{channel}] {name} · {message}");
    Some(event(kind, "message", text, &[sender, target]))
}

// CMaNGOS chat commands send optional system notices (mangos_string
// 108..114). Neither a teleport nor a player's appearance proves GM action.
fn transfer_notice(row: &Value) -> Option<Activity> {
    if row["sender_guid"] != 0 {
        return None;
    }
    let message = row["message"].as_str()?.trim();
    let kind = if [
        "You are summoning ",
        "You are being summoned by ",
        "Вас призывает ",
        "Вы призываете ",
        "Вас призвал ",
    ]
    .iter()
    .any(|prefix| message.starts_with(prefix))
    {
        "GM_SUMMON"
    } else if [
        "You are being teleported by ",
        "You are teleporting ",
        "Вас телепортирует ",
        "Вы телепортируете ",
    ]
    .iter()
    .any(|prefix| message.starts_with(prefix))
    {
        "GM_TELEPORT"
    } else if message.ends_with(" is appearing to your location.")
        || (message.starts_with("Appearing at ") && message.ends_with("'s location."))
        || message.ends_with(" перемещается к вам.")
    {
        "GM_APPEAR"
    } else {
        return None;
    };
    // Keep the original localized text in JSON, omit player link markup in
    // the event. The link carries a name, not a GUID.
    let text = if let Some((before, link)) = message.split_once("|Hplayer:")
        && let Some((_, display)) = link.split_once("|h")
        && let Some((player, after)) = display.split_once("|h")
    {
        let before = before.strip_suffix("|cffffffff").unwrap_or(before);
        let after = after.strip_prefix("|r").unwrap_or(after);
        format!("{before}{player}{after}")
    } else {
        message.to_owned()
    };
    let mut entry = event(kind, "message", text, &[]);
    entry.details = &[("Channel", "message_type")];
    Some(entry)
}
