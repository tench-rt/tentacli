//! Early client, editor and shard-extension messages. Preserve unstructured
//! resource data as a single byte range instead of guessing its contents.
use super::{Fields, Opcode, Text};
use crate::plugins::games::uo::inspection::masks;
use anyhow::Result;

pub(super) fn inspect(f: &mut Fields, opcode: u8) -> Result<bool> {
    match opcode {
        Opcode::EDIT_OBJECT => layout!(
            f,
            action: u8,
            x: u16,
            y: u16,
            graphic: u16,
            z: i8,
            hue: u16
        ),
        Opcode::EDIT_TILE_DATA => {
            layout!(
                f,
                tile: u16,
                flags: mask(4, masks::TILE),
                weight: u8,
                quality: u8,
                reserved: u16,
                unknown: u8,
                quantity: u8,
                animation: u16,
                unknown2: u8,
                hue: u8,
                unknown3: u8,
                value: u8,
                height: u8,
                name: fixed(20)
            )
        }
        Opcode::EDIT_NPC_DATA => layout!(f, template: u16),
        Opcode::EDIT_TEMPLATE_DATA => {
            if f.has("template") {
                f.tail("template")?;
            }
        }
        Opcode::EDIT_HUE_DATA => layout!(f, hue_data: bytes(214)),
        Opcode::PAPERDOLL_OLD => layout!(f, paperdoll_data: bytes(60)),
        Opcode::CHANGE_ELEVATION => layout!(f, x: u16, y: u16, delta: i8),
        Opcode::ADD_SCRIPT | Opcode::SCRIPT_NAMES | Opcode::EDIT_SCRIPT | Opcode::ATTACH_SCRIPT => {
            layout!(f, script_data: tail)
        }
        Opcode::EDIT_NPC_SPEECH => layout!(f, speech_data: tail),
        Opcode::CONTROL_ANIMATION => layout!(f, animation: bytes(3)),
        Opcode::EXPLOSION => layout!(f, effect: bytes(7)),
        Opcode::ADD_RESOURCE => {
            layout!(
                f,
                resource_marker: marker(2),
                tile: u16,
                resource: fixed(128),
                food: fixed(128),
                shelter: fixed(128),
                desire: fixed(128),
                production: fixed(128),
                consumer: bool_field(4),
                producer: bool_field(4)
            )
        }
        Opcode::RESOURCE_TILE_DATA | Opcode::RESOURCE_DATA | Opcode::SEND_RESOURCES => {
            layout!(f, resource_data: tail)
        }
        Opcode::MOVE_OBJECT => layout!(f, serial: u32, delta_z: i8, delta_y: i8, delta_x: i8),
        Opcode::REMOVE_FROM_GROUP => layout!(f, player: u32, target: u32),
        Opcode::SHIP => layout!(f, action: u8),
        Opcode::RESOURCE_VERSIONS => layout!(f, versions: bytes(36)),
        Opcode::UPDATE_STATICS => {
            f.u32("block")?;
            let count = f.count("count", 4, "items")?;
            f.u32("extra")?;
            f.list("items", count, |f| {
                layout!(f, graphic: le16, x: u8, y: u8, z: i8, hue: le16);
                Ok(())
            })?;
        }
        Opcode::UPDATE_TERRAIN => layout!(f, block: u32, terrain: bytes(196)),
        Opcode::UPDATE_TERRAIN_DATA => layout!(f, terrain: tail),
        Opcode::UPDATE_ART => layout!(f, art: tail),
        Opcode::UPDATE_ANIMATION => layout!(f, animation_data: bytes(552)),
        Opcode::UPDATE_HUES => layout!(f, hue_data: bytes(712)),
        Opcode::VERSION_OK => layout!(f, version: u32),
        Opcode::NEW_ART => layout!(f, tile: u32, art: tail),
        Opcode::NEW_TERRAIN => layout!(f, x: u16, y: u16, graphic: u16, width: u16, height: u16),
        Opcode::NEW_ANIMATION => {
            f.alias("frame_interval_steps", "interval");
            f.alias("start_interval_steps", "start");
            layout!(
                f,
                tile: u32,
                frames: bytes(64),
                reserved: u8,
                count: u8,
                frame_interval_steps: u8,
                start_interval_steps: u8
            )
        }
        Opcode::NEW_HUES => {
            layout!(f, hue: u32, colors: bytes(64), start: u16, end: u16, name: fixed(20))
        }
        Opcode::DELETE_ART => layout!(f, graphic: u32),
        Opcode::CHECK_VERSION => layout!(f, version: bytes(8)),
        Opcode::BOARD_HEADER | Opcode::BOARD_MESSAGE | Opcode::BOARD_POST => {
            layout!(f, board_data: tail)
        }
        Opcode::UPDATE_REGIONS => layout!(f, region_data: bytes(109)),
        Opcode::NEW_REGION => {
            layout!(
                f,
                name: fixed(40),
                reserved: u32,
                x: u16,
                y: u16,
                width: u16,
                height: u16,
                z_min: i16,
                z_max: i16,
                description: fixed(40),
                sound: u16,
                music: u16,
                night_sound: u16,
                dungeon: boolean,
                light: u16
            )
        }
        Opcode::NEW_CONTEXT_EFFECT | Opcode::UPDATE_CONTEXT_EFFECT => layout!(f, effect_data: tail),
        Opcode::RESTART_VERSION => layout!(f, version: u8),
        Opcode::SERVER_LISTING | Opcode::SERVER_LIST_ADD => layout!(f, server_data: tail),
        Opcode::SERVER_LIST_REMOVE => layout!(f, index: u32),
        Opcode::DELETE_STATIC => layout!(f, x: u16, y: u16, z: i16, graphic: u16),
        Opcode::MOVE_STATIC => {
            layout!(
                f,
                x: u16,
                y: u16,
                z: i16,
                graphic: u16,
                delta_z: i16,
                delta_y: i16,
                delta_x: i16
            )
        }
        Opcode::LOAD_AREA => layout!(f, area: bytes(12)),
        Opcode::LOAD_AREA_REQUEST => {}
        Opcode::SIMPED => layout!(f, data: bytes(20)),
        Opcode::CHANGE_SPEECH_COLORS => layout!(f, speech: u16, emote: u16),
        Opcode::NOTIFY_FRIEND => layout!(f, status: u16),
        Opcode::USE_KEY => layout!(f, key: u32, target: u32),
        Opcode::RESOURCE_QUERY => layout!(f, resource: u32, index: u32),
        Opcode::SEQUENCE => layout!(f, sequence: u8),
        Opcode::GOD_VIEW_QUERY => layout!(f, mode: u8),
        Opcode::GOD_VIEW_DATA => layout!(f, view: tail),
        Opcode::MOVE_CHARACTER => layout!(f, character: tail),
        Opcode::CHANGE_PASSWORD => layout!(f, credentials: secret(68)),
        Opcode::TRIGGER_EDIT => layout!(f, trigger: tail),
        Opcode::UPDATE_MULTI_DATA => layout!(f, multi: tail),
        Opcode::UPDATE_SKILL_DATA => layout!(f, skills: tail),
        Opcode::GAME_CENTRAL_MONITOR => layout!(f, kind: u8, value: u32, data: tail),
        Opcode::REQUEST_ASSISTANCE => layout!(f, data: bytes(308)),
        Opcode::GM_SINGLE => layout!(f, data: bytes(50)),
        Opcode::TARGET_OBJECT_LIST => layout!(f, targets: tail),
        Opcode::INVALID_MAP => layout!(f, map_data: bytes(202)),
        Opcode::ORION_MESSAGE => orion(f)?,
        Opcode::RAZOR_HANDSHAKE => layout!(f, handshake: tail),
        _ => return Ok(false),
    }
    Ok(true)
}

// Orion messages carry commands for the client and its plugins. Decoding a
// command never executes it or modifies the session.
fn orion(f: &mut Fields) -> Result<()> {
    let command = f.u16("command")?;
    let name = match command {
        50 => "FEATURES",
        51 => "IGNORE_TILES",
        52 => "VERSION",
        100 => "CLOSE_GUMP",
        101 => "SELECT_MENU",
        102 => "CAST_SPELL",
        103 => "USE_SKILL",
        104 => "DRAW_STATUS_BAR",
        105 => "CLOSE_STATUS_BAR",
        106 => "CHECK_TRADE",
        107 => "CLOSE_TRADE",
        108 => "UNICODE_SPEECH",
        109 => "RENAME_MOUNT",
        110 => "RECONNECT",
        111 => "PLAY_MACRO",
        112 => "MOVE_PAPERDOLL",
        113 => "USE_ABILITY",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        50 => layout!(f, features: mask(4, &[])),
        51 => {
            let count = f.count("tile_count", 2, "tiles")?;
            f.list("tiles", count, |f| {
                f.u16("graphic")?;
                Ok(())
            })?;
            let count = f.count("range_count", 2, "ranges")?;
            f.list("ranges", count, |f| {
                layout!(f, first: u16, last: u16);
                Ok(())
            })?;
        }
        52 if f.has("version") => layout!(f, version: u32),
        52 | 110 => {}
        100 => layout!(f, serial: u32, gump: u32, all: boolean),
        101 => layout!(f, serial: u32, menu: u32, index: u32),
        102 => layout!(f, spell: u32),
        103 => layout!(f, skill: u32),
        104 => layout!(f, serial: u32, x: i32, y: i32, minimized: boolean),
        105 => layout!(f, serial: u32),
        106 => layout!(f, trade: u32, accepted: boolean),
        107 => layout!(f, trade: u32),
        108 => layout!(f, hue: u16, text: remainder_text(Text::Little)),
        109 => layout!(f, serial: u32, name: remainder_text(Text::Utf8)),
        111 => {
            let count = f.count("count", 2, "steps")?;
            f.list("steps", count, |f| {
                layout!(f, name: terminated(Text::Utf8), parameter: terminated(Text::Utf8));
                Ok(())
            })?;
        }
        112 => layout!(f, serial: u32, x: i32, y: i32),
        113 => layout!(f, ability: u8),
        _ => f.tail("message")?,
    }
    Ok(())
}
