use super::{Fields, Text};
use crate::plugins::games::uo::inspection::{masks, spells};
use anyhow::{Result, ensure};

pub(super) fn extended(f: &mut Fields, outgoing: bool) -> Result<()> {
    let command = f.u16("command")?;
    let name = match command {
        0x00 => "EMPTY",
        0x01 => "FAST_WALK_STACK",
        0x02 => "FAST_WALK_KEY",
        0x04 => "CLOSE_GUMP",
        0x05 => "SCREEN_SIZE",
        0x06 => "PARTY",
        0x07 => "QUEST_ARROW_CLICK",
        0x08 => "MAP_CHANGE",
        0x09 => "DISARM",
        0x0A => "STUN",
        0x0B => "LANGUAGE",
        0x0C => "CLOSE_STATUS",
        0x0E => "ANIMATE",
        0x0F => "CLIENT_TYPE",
        0x10 if outgoing => "QUERY_PROPERTIES",
        0x10 => "EQUIPMENT_INFO",
        0x11 => "UNHANDLED",
        0x13 => "CONTEXT_MENU_REQUEST",
        0x14 => "CONTEXT_MENU",
        0x15 => "CONTEXT_MENU_RESPONSE",
        0x16 => "CLOSE_WINDOW",
        0x17 => "CODEX_OF_WISDOM",
        0x18 => "MAP_PATCHES",
        0x19 => "EXTENDED_STATS",
        0x1A => "STAT_LOCK",
        0x1B => "SPELLBOOK",
        0x1C => "CAST_SPELL",
        0x1D => "HOUSE_REVISION",
        0x1E => "HOUSE_REQUEST",
        0x20 => "HOUSE_DESIGN",
        0x21 => "CLEAR_ABILITY",
        0x22 => "DAMAGE",
        0x24 => "UNHANDLED",
        0x25 => "SPECIAL_ABILITY",
        0x26 => "SPEED_MODE",
        0x2A => "CHANGE_RACE",
        0x2B => "ANIMATION",
        0x2C => "TARGETED_ITEM",
        0x2D => "TARGETED_SPELL",
        0x2E => "TARGETED_SKILL",
        0x2F => "HOUSE_MENU",
        0x30 => "TARGET_RESOURCE",
        0x31 => "BANDAGE_TIMER",
        0x32 => "TOGGLE_FLYING",
        0x33 => "BOAT_MOVEMENT",
        0xBEEF => "CLASSICUO",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        0x00 | 0x09 | 0x0A | 0x21 => {}
        0x01 => f.records("keys", 4, |f| {
            f.u32("key")?;
            Ok(())
        })?,
        0x02 => layout!(f, key: u32),
        0x04 => layout!(f, gump: u32, button: u32),
        0x05 => layout!(f, width: u32, height: u32),
        0x06 => party(f, outgoing)?,
        0x07 => layout!(f, right_click: boolean),
        0x08 => layout!(f, map: u8),
        0x0B => layout!(f, language: fixed(4)),
        0x0C | 0x13 | 0x1E => layout!(f, serial: u32),
        0x0E => layout!(f, action: u32),
        0x0F => layout!(f, marker: u8, client_flags: client_mask),
        0x10 if outgoing => layout!(f, serial: u32),
        0x10 => equipment(f)?,
        0x14 => context_menu(f)?,
        0x15 => layout!(f, serial: u32, index: u16),
        0x16 => layout!(f, window: u32, serial: u32),
        0x17 => layout!(f, enabled: boolean, message: u32, presentation: u8),
        0x18 => {
            let count = f.count("count", 4, "maps")?;
            f.list("maps", count, |f| {
                layout!(f, static_blocks: u32, land_blocks: u32);
                Ok(())
            })?;
        }
        0x19 => stats(f)?,
        0x1A => layout!(f, stat: u8, lock: u8),
        0x1B => {
            layout!(f, spellbook_marker: marker(2), serial: u32, graphic: u16);
            let offset = u32::from(f.u16("offset")?);
            if f.reading() {
                let bytes = f
                    .rest()
                    .get(..8)
                    .ok_or_else(|| anyhow::anyhow!("Missing spellbook mask"))?;
                let mask = u64::from_le_bytes(bytes.try_into()?);
                let spells = (0..64)
                    .filter(|i| mask & (1u64 << i) != 0)
                    .map(|i| {
                        let id = offset + i;
                        match u16::try_from(id).ok().and_then(spells::name) {
                            Some(name) => format!("{name} #{id}"),
                            None => format!("SPELL_{id}"),
                        }
                    })
                    .collect::<Vec<_>>();
                let names = if spells.is_empty() {
                    "NONE".to_string()
                } else {
                    spells.join(" | ")
                };
                f.bytes("spells", 8)?;
                f.derived_from(
                    "spells_decoded",
                    "spells",
                    format!("0x{mask:016X}: {names}"),
                );
            } else {
                f.bytes("spells", 8)?;
                f.annotation("spells_decoded", "spells", "");
            }
        }
        0x1C => {
            if f.u16("source")? == 1 {
                f.u32("spellbook")?;
            }
            spell(f)?;
        }
        0x1D => layout!(f, serial: u32, revision: u32),
        0x20 => layout!(f, serial: u32, action: u8, graphic: u16, x: u16, y: u16, z: i8),
        0x22 => layout!(f, kind: u8, serial: u32, amount: u8),
        0x24 => {
            if f.has("value") {
                f.u8("value")?;
            }
        }
        0x25 => {
            spell(f)?;
            f.boolean("active")?;
        }
        0x26 => layout!(f, mode: u8),
        0x2A if outgoing => {
            if f.has("skin_hue") {
                layout!(f, skin_hue: u16, hair: u16, hair_hue: u16, beard: u16, beard_hue: u16);
            }
        }
        0x2A => layout!(f, female: boolean, race: u8),
        0x2B => layout!(f, serial: u16, animation: u8, frames: u8),
        0x2C => layout!(f, item: u32, target: u32),
        0x2D => {
            spell(f)?;
            f.u32("target")?;
        }
        0x2E => layout!(f, skill: u16, target: u32),
        0x2F => layout!(f, action: u8, arguments: tail),
        0x30 => layout!(f, serial: u32, resource: u16),
        0x31 => {
            f.alias("duration_seconds", "duration");
            layout!(f, mode: u16, graphic: u32, duration_seconds: u32);
        }
        0x32 => layout!(f, mode: u16, reserved: u32),
        0x33 => layout!(f, serial: u32, direction: u8, facing: u8, speed: u8),
        0xBEEF => layout!(f, plugin_command: u16, arguments: tail),
        _ => f.tail("arguments")?,
    }
    Ok(())
}

fn spell(f: &mut Fields) -> Result<()> {
    let id = f.u16("spell")?;
    if let Some(name) = spells::name(id) {
        f.label("spell", name);
    }
    Ok(())
}

fn party(f: &mut Fields, outgoing: bool) -> Result<()> {
    let action = f.u8("action")?;
    let name = match action {
        1 if outgoing => "INVITE",
        1 => "MEMBER_LIST",
        2 => "REMOVE",
        3 => "PRIVATE_MESSAGE",
        4 => "PARTY_MESSAGE",
        6 => "LOOT_PERMISSION",
        7 => "INVITATION",
        8 => "ACCEPT",
        9 => "DECLINE",
        _ => "UNKNOWN",
    };
    f.label("action", name);
    match action {
        1 | 2 if !outgoing => {
            let count = f.count("count", 1, "members")?;
            if action == 2 {
                f.u32("removed")?;
            }
            f.list("members", count, |f| {
                f.u32("serial")?;
                Ok(())
            })?;
        }
        1 | 2 | 7..=9 => layout!(f, serial: u32),
        3 | 4 => {
            if !outgoing || action == 3 {
                f.u32("serial")?;
            }
            f.remainder_text("text", Text::Big)?;
        }
        6 => layout!(f, can_loot: boolean),
        _ => f.tail("data")?,
    }
    Ok(())
}

fn context_menu(f: &mut Fields) -> Result<()> {
    let version = f.u16("version")?;
    f.u32("serial")?;
    let count = f.u8("count")?;
    f.list("entries", count.into(), |f| {
        if version == 2 {
            layout!(f, localized_text_id: u32, index: u16);
        } else {
            f.u16("index")?;
            let number = f.u16("number")?;
            f.derived_from("localized_text_id", "number", 3_000_000 + u32::from(number));
        }
        if f.u16("flags")? & 0x20 != 0 {
            f.u16("hue")?;
        }
        Ok(())
    })
}

fn equipment(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, localized_text_id: u32);
    if f.rest().starts_with(&(-3i32).to_be_bytes()) {
        layout!(f, crafter_marker: i32, crafter: text16);
    }
    if f.rest().starts_with(&(-4i32).to_be_bytes()) {
        f.i32("unidentified")?;
    }
    let bytes = f.rest().len();
    ensure!(
        bytes >= 4 && (bytes - 4).is_multiple_of(6),
        "Invalid equipment information"
    );
    f.list("attributes", (bytes - 4) / 6, |f| {
        layout!(f, localized_text_id: u32, charges: i16);
        Ok(())
    })?;
    ensure!(f.i32("terminator")? == -1, "Missing equipment terminator");
    Ok(())
}

fn stats(f: &mut Fields) -> Result<()> {
    let version = f.u8("version")?;
    f.u32("serial")?;
    match version {
        0 => layout!(f, bonded: boolean),
        2 | 5 => {
            f.u8("update")?;
            let start = f.position();
            let locks = f.u8("locks")?;
            if locks != 0xFF {
                for (key, shift) in [
                    ("strength_lock", 4),
                    ("dexterity_lock", 2),
                    ("intelligence_lock", 0),
                ] {
                    f.derived(key, (locks >> shift) & 3);
                    f.bits(key, start, 6 - shift..8 - shift);
                }
            }
            if version == 5 && f.has("status") {
                layout!(f, status: u8, animation: u16, frame: u16);
                if f.has("reserved") {
                    f.u16("reserved")?;
                }
            }
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

pub(super) fn encoded(f: &mut Fields) -> Result<()> {
    f.u32("serial")?;
    let command = f.u16("command")?;
    let name = match command {
        0x02 => "HOUSE_BACKUP",
        0x03 => "HOUSE_RESTORE",
        0x04 => "HOUSE_COMMIT",
        0x05 => "HOUSE_DELETE",
        0x06 => "HOUSE_BUILD",
        0x0A | 0x0F => "HOUSE_ACTION",
        0x0C => "HOUSE_EXIT",
        0x0D => "HOUSE_STAIRS",
        0x0E => "HOUSE_SYNC",
        0x10 => "HOUSE_CLEAR",
        0x12 => "HOUSE_FLOOR",
        0x13 => "HOUSE_ROOF",
        0x14 => "HOUSE_REMOVE_ROOF",
        0x19 => "SET_ABILITY",
        0x1A => "HOUSE_REVERT",
        0x1E => "EQUIP_LAST_WEAPON",
        0x28 => "GUILD_MENU",
        0x32 => "QUEST_MENU",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        0x05 | 0x06 | 0x0D | 0x13 | 0x14 => {
            layout!(f, graphic_type: u8, graphic: u32, x_type: u8, x: i32, y_type: u8, y: i32);
            if matches!(command, 0x05 | 0x13 | 0x14) {
                layout!(f, z_type: u8, z: i32);
            }
        }
        0x12 => layout!(f, level_type: u8, level: u32),
        0x19 => layout!(f, ability_type: u8, ability: u32),
        _ if name == "UNKNOWN" => return f.tail("arguments"),
        _ => {}
    }
    if f.has("terminator") {
        f.u8("terminator")?;
    }
    Ok(())
}

pub(super) fn assist_version(f: &mut Fields, outgoing: bool) -> Result<()> {
    // ServUO reads a numeric version followed by the client name. ModernUO
    // also accepts assistant names without the four-byte version prefix.
    let text_only = if f.reading() {
        let text = f.rest().strip_suffix(&[0]).unwrap_or(f.rest());
        !text.is_empty() && text.iter().all(|b| b.is_ascii_graphic() || *b == b' ')
    } else {
        f.has("assistant")
    };
    if outgoing && text_only {
        return f.remainder_text("assistant", Text::Utf8);
    }
    if f.has("version") {
        f.u32("version")?;
    }
    if f.has("client") {
        f.terminated("client", Text::Utf8)?;
    }
    Ok(())
}

pub(super) fn krrios(f: &mut Fields, outgoing: bool) -> Result<()> {
    let action = f.u8("action")?;
    f.label(
        "action",
        match (action, outgoing) {
            (0, true) => "QUERY_PARTY",
            (1, true) => "QUERY_GUILD",
            (1, false) => "PARTY_LOCATIONS",
            (2, false) => "GUILD_MEMBERS",
            (0xFE, false) => "ASSISTANT_FEATURES",
            (0xFF, true) => "RAZOR_ACK",
            _ => "UNKNOWN",
        },
    );
    match (action, outgoing) {
        (0 | 0xFF, true) => {}
        (1, true) => layout!(f, locations: boolean),
        (0xFE, false) => layout!(f, disallowed_features: mask(8, masks::ASSISTANT)),
        (1 | 2, false) => {
            let locations = action == 1 || f.boolean("locations")? != 0;
            f.until_zero("members", 4, |f| {
                f.u32("serial")?;
                if locations {
                    layout!(f, x: u16, y: u16, map: u8);
                    if action == 2 {
                        f.u8("hits")?;
                    }
                }
                Ok(())
            })?;
        }
        _ => f.tail("data")?,
    }
    Ok(())
}
