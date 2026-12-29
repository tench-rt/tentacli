use anyhow::{Result, ensure};
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::spells;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

fn extended(f: &mut Fields, outgoing: bool) -> Result<()> {
    // The outer opcode 0xBF multiplexes a big-endian command word. Check direction before
    // interpreting 0x10 or 0x2A.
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
        // The initial fast-walk list occupies the rest of the frame. The 0x02 form carries a
        // single movement token.
        0x01 => f.records("keys", 4, |f| {
            f.u32("key")?;
            Ok(())
        })?,
        0x02 => layout!(f, key: u32),
        // The server selects a gump and the button associated with closing it. The next
        // variant carries client screen dimensions in pixels.
        0x04 => layout!(f, gump: u32, button: u32),
        0x05 => layout!(f, width: u32, height: u32),
        0x06 => party(f, outgoing)?,
        0x07 => layout!(f, right_click: boolean),
        // The facet selector changes the map used to interpret subsequent tile coordinates.
        0x08 => layout!(f, map: u8),
        0x0B => layout!(f, language: fixed(4)),
        0x0C | 0x13 | 0x1E => layout!(f, serial: u32),
        0x0E => layout!(f, action: u32),
        0x0F => layout!(f, marker: u8, client_flags: client_mask),
        // Clients query properties by serial. The server uses this selector for equipment
        // information with optional markers.
        0x10 if outgoing => layout!(f, serial: u32),
        0x10 => equipment(f)?,
        0x14 => context_menu(f)?,
        0x15 => layout!(f, serial: u32, index: u16),
        0x16 => layout!(f, window: u32, serial: u32),
        0x17 => layout!(f, enabled: boolean, message: u32, presentation: u8),
        0x18 => {
            // One pair of static and land patch counts per facet. The facet is identified by
            // its position in the list.
            let count = f.count("count", 4, "maps")?;
            f.list("maps", count, |f| {
                layout!(f, static_blocks: u32, land_blocks: u32);
                Ok(())
            })?;
        }
        0x19 => stats(f)?,
        // Stat 0 strength, 1 dexterity, 2 intelligence. Lock 0 allows gain, 1 allows loss and
        // 2 freezes the value.
        0x1A => layout!(f, stat: u8, lock: u8),
        0x1B => {
            layout!(f, spellbook_marker: marker(2), serial: u32, graphic: u16);
            // Spellbook presence bits are little-endian inside this big-endian packet. Bit i
            // selects spell ID offset + i.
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
            // Source 1 includes the spellbook serial before the spell ID. Other sources omit
            // it.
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
        // The server specifies gender and race. The reply can carry the selected appearance
        // hues or be empty on cancellation.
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
        // The duration for this client effect is in seconds, independent of animation frames.
        0x31 => {
            f.alias("duration_seconds", "duration");
            layout!(f, mode: u16, graphic: u32, duration_seconds: u32);
        }
        0x32 => layout!(f, mode: u16, reserved: u32),
        // Boat travel direction and bow facing are independent, allowing sideways movement.
        0x33 => layout!(f, serial: u32, direction: u8, facing: u8, speed: u8),
        // The plugin command has a separate namespace. Its remaining arguments have no common
        // layout.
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
        // Party updates replace the member list. On removal a serial precedes the remaining
        // members and is excluded from their count.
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
        // Private messages carry a peer serial. Outgoing party-wide speech has no addressee.
        // Incoming speech identifies the speaker in both cases.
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
        // Version 2 sends the full cliloc before the selection index. Legacy entries put the
        // index first and add 3,000,000 to a short string number.
        if version == 2 {
            layout!(f, localized_text_id: u32, index: u16);
        } else {
            f.u16("index")?;
            let number = f.u16("number")?;
            f.derived_from("localized_text_id", "number", 3_000_000 + u32::from(number));
        }
        // Menu flags include disabled (0x01), arrow (0x02) and highlight (0x04). Only bit
        // 0x20 appends a hue word.
        if f.u16("flags")? & 0x20 != 0 {
            f.u16("hue")?;
        }
        Ok(())
    })
}

fn equipment(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, localized_text_id: u32);
    // Optional equipment markers are signed. -3 introduces a crafter name and -4 marks an
    // unidentified item.
    if f.rest().starts_with(&(-3i32).to_be_bytes()) {
        layout!(f, crafter_marker: i32, crafter: text16);
    }
    if f.rest().starts_with(&(-4i32).to_be_bytes()) {
        f.i32("unidentified")?;
    }
    // Each six-byte property is a cliloc plus signed charge count. Reserve the final four
    // bytes for the -1 marker.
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
            // 0xFF leaves the stat locks untouched. Otherwise bits 5..4, 3..2 and 1..0 encode
            // strength, dexterity and intelligence respectively.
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
            // Version 5 can append a status animation and frame after the lock byte. Short
            // forms stop at the locks.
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

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        extended(f, outgoing)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
