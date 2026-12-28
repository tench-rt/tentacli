use super::{Config, Fields, Opcode, Text, dialogs, items, messages};
use crate::plugins::games::uo::inspection::labels::{LAYERS, LOCKS, SKILLS, grid_index, speech};
use crate::plugins::games::uo::inspection::spells;
use anyhow::Result;

pub(super) fn inspect(f: &mut Fields, opcode: u8, config: &Config) -> Result<bool> {
    match opcode {
        Opcode::CREATE_CHARACTER_OLD | Opcode::CREATE_CHARACTER => create(f, opcode)?,
        Opcode::DISCONNECT => layout!(f, serial: u32),
        Opcode::MOVE_REQUEST => {
            layout!(f, direction: direction, sequence: u8, fast_walk_key: u32);
        }
        Opcode::ASCII_SPEECH => {
            let kind = f.u8("message_type")?;
            if let Some(label) = speech(kind.into()) {
                f.label("message_type", label);
            }
            match kind {
                0x20 => layout!(f, acknowledgement: tail),
                _ => layout!(f, hue: hue, font: font(opcode), text: terminated(Text::Utf8)),
            }
        }
        Opcode::GOD_MODE_REQUEST => layout!(f, enabled: boolean),
        Opcode::ATTACK_REQUEST
        | Opcode::DOUBLE_CLICK
        | Opcode::SINGLE_CLICK
        | Opcode::MOBILE_NAME => f.serial("serial")?,
        Opcode::LIFT_ITEM => layout!(f, serial: serial, amount: u16),
        Opcode::DROP_ITEM => {
            layout!(f, serial: serial, x: u16, y: u16, z: i8);
            if config.game.version >= [6, 0, 1, 7] {
                let index = f.u8("grid_index")?;
                f.annotation("grid_index_description", "grid_index", grid_index(index));
            }
            f.u32("container")?;
        }
        Opcode::TEXT_COMMAND => text_command(f)?,
        Opcode::EQUIP_REQUEST => layout!(
            f,
            serial: serial,
            layer: named_byte(LAYERS),
            mobile: serial
        ),
        Opcode::MOVE_ACK => layout!(f, reserved: u16),
        Opcode::MOBILE_QUERY => {
            f.u32("marker")?;
            match f.u8("query")? {
                4 => f.label("query", "Status"),
                5 => f.label("query", "Skills"),
                _ => {}
            }
            f.serial("serial")?;
        }
        Opcode::SKILLS => {
            if let Some(name) = SKILLS.get(f.u16("skill")? as usize) {
                f.label("skill", name);
            }
            f.named_byte("lock", LOCKS)?;
        }
        Opcode::UPDATE_STATICS => {
            // UO Live block checksums share the map-edit packet ID.
            layout!(f, block: u32, reserved: reserved(6), command: u8, map: u8);
            f.records("checksums", 2, |f| {
                f.u16("checksum")?;
                Ok(())
            })?;
        }
        Opcode::VENDOR_BUY | Opcode::SELL_REPLY => items::vendor(f, opcode)?,
        Opcode::PLAY_CHARACTER => layout!(
            f,
            marker: u32,
            name: fixed(30),
            reserved: u16,
            client_flags: client_mask,
            padding: skip(24),
            slot: u32,
            client_ip: ipv4
        ),
        Opcode::WAR_MODE => layout!(f, enabled: boolean, reserved: bytes(3)),
        Opcode::PING => layout!(f, sequence: u8),
        Opcode::RENAME_CHARACTER => layout!(f, serial: u32, name: fixed(30)),
        Opcode::MENU_RESPONSE => layout!(
            f,
            serial: u32,
            menu: u16,
            index: u16,
            graphic: u16,
            hue: hue
        ),
        Opcode::ACCOUNT_LOGIN | Opcode::ACCOUNT_LOGIN_EXTENDED => {
            layout!(f, account_name: fixed(30), password: secret(30));
            if f.has("next_login_key") {
                f.u8("next_login_key")?;
            }
            if f.has("extra") {
                f.tail("extra")?;
            }
        }
        Opcode::DELETE_CHARACTER => {
            if f.reading() {
                f.secret("password", 30)?;
            } else {
                if f.has("password") {
                    anyhow::ensure!(
                        f.value::<String>("password")? == "<redacted>",
                        "Expected an empty password slot"
                    );
                }
                f.push(&[0; 30])?;
            }
            layout!(f, slot: u32, client_ip: ipv4);
        }
        Opcode::CREATE_CHARACTER_EC => create_enhanced(f)?,
        Opcode::GAME_LOGIN => {
            layout!(f, key: secret(4), account_name: fixed(30), password: secret(30))
        }
        Opcode::HELP_REQUEST => layout!(f, reserved: reserved(257)),
        Opcode::SELECT_SERVER => layout!(f, index: u16),
        Opcode::SYSTEM_INFO => {
            layout!(
                f,
                major: u8,
                minor: u16,
                build: u8,
                operating_system: fixed(32),
                processor: fixed(32),
                graphics: fixed(32),
                audio: fixed(32),
                screen_width: u16,
                screen_height: u16,
                memory: u32,
                disk: u32,
                reserved: u32
            )
        }
        Opcode::TIP_REQUEST => layout!(f, index: u16, kind: u8),
        Opcode::TEXT_ENTRY_REPLY => {
            layout!(f, serial: u32, parent: u8, button: u8, accepted: boolean);
            f.sized_text("text", Text::Utf8, false, true)?;
        }
        Opcode::UNICODE_SPEECH => messages::speech(f)?,
        Opcode::GUMP_RESPONSE => dialogs::gump_reply(f)?,
        Opcode::CHAT_COMMAND => {
            layout!(f, language: fixed(4));
            let command = f.u16("command")?;
            f.label(
                "command",
                match command {
                    0x41 => "CHANGE_PASSWORD",
                    0x43 => "LEAVE_CHANNEL",
                    0x61 => "CHANNEL_MESSAGE",
                    0x62 => "JOIN_CHANNEL",
                    0x63 => "CREATE_CHANNEL",
                    0x65 => "PRIVATE_MESSAGE",
                    0x7A => "EMOTE",
                    _ => "UNKNOWN",
                },
            );
            if f.reading() && matches!(command, 0x41 | 0x62 | 0x63) {
                // Password changes, joining and creating channels may include a password.
                f.secret("arguments", f.rest().len())?;
            } else {
                f.remainder_text("arguments", Text::Big)?;
            }
        }
        Opcode::OPEN_CHAT => layout!(f, flags: u8, name: text(62, Text::Big)),
        Opcode::OBJECT_HELP_REQUEST => layout!(f, serial: u32, language_id: u8, language: fixed(3)),
        Opcode::CLIENT_VERSION => layout!(f, version: terminated(Text::Utf8)),
        Opcode::LOGOUT_ACK => layout!(f, reason: u8),
        Opcode::OBJECT_PROPERTIES => f.records("objects", 4, |f| f.serial("serial"))?,
        Opcode::CLIENT_METRICS => metrics(f)?,
        Opcode::BUG_REPORT => {
            layout!(f, language: fixed(4), category: u16, text: remainder_text(Text::Big))
        }
        Opcode::CLIENT_TYPE => {
            if config.game.version < [5, 0, 9, 0] {
                f.u16("length")?;
            }
            f.marker("client_type_marker", 2)?;
            // Some clients send a 16-bit type followed by the version string.
            if (f.reading() && f.rest().len() > 4) || (!f.reading() && f.has("version")) {
                layout!(f, client_type: u16, version: remainder_text(Text::Utf8));
            } else {
                f.u32("client_type")?;
            }
        }
        Opcode::EQUIP_MACRO | Opcode::UNEQUIP_MACRO => {
            let count = f.count("count", 1, "items")?;
            f.list("items", count, |f| {
                if opcode == Opcode::EQUIP_MACRO {
                    f.u32("serial")?;
                } else {
                    f.u16("layer")?;
                }
                Ok(())
            })?;
        }
        Opcode::LOGIN_SEED => layout!(
            f,
            seed: u32,
            major: u32,
            minor: u32,
            build: u32,
            revision: u32
        ),
        Opcode::CRASH_REPORT => crash(f)?,
        Opcode::OPEN_STORE => {}
        Opcode::PUBLIC_HOUSE_CONTENT => layout!(f, visible: boolean),
        _ => return Ok(false),
    }
    Ok(true)
}

fn text_command(f: &mut Fields) -> Result<()> {
    let command = f.u8("command")?;
    let name = match command {
        0x00 => "GO",
        0x24 => "USE_SKILL",
        0x27 => "CAST_FROM_BOOK",
        0x2F => "USE_SCROLL",
        0x43 => "OPEN_SPELLBOOK",
        0x56 => "CAST_SPELL",
        0x58 => "OPEN_DOOR",
        0xC7 => "ANIMATE",
        0xF4 => "INVOKE_VIRTUE",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        0x43 if f.has("book") => layout!(f, book: u8),
        0x58 if f.has("reserved") => layout!(f, reserved: u8),
        0x43 | 0x58 => {}
        0x27 | 0x2F | 0x56 => spell_arguments(f, command)?,
        _ => f.remainder_text("arguments", Text::Utf8)?,
    }
    Ok(())
}

// 0x12 carries decimal text. ServUO reads a spell ID and optional book
// serial for 0x27, but the first argument of 0x2F is a scroll serial.
fn spell_arguments(f: &mut Fields, command: u8) -> Result<()> {
    let start = f.position();
    let input = f.rest();
    f.remainder_text("arguments", Text::Utf8)?;
    if !f.reading() {
        for key in ["spell", "spell_name", "spellbook", "item", "target"] {
            f.annotation(key, "arguments", "");
        }
        return Ok(());
    }

    let Ok(text) = std::str::from_utf8(input) else {
        return Ok(());
    };
    let text = text.trim_end_matches('\0');
    let mut rest = text;
    let mut number = |key: &str| {
        rest = rest.trim_ascii_start();
        let offset = text.len() - rest.len();
        let part = rest.split_ascii_whitespace().next()?;
        rest = &rest[part.len()..];
        let value = part.parse::<u32>().ok()?;
        f.derived(key, value);
        f.span(key, start + offset, part.len());
        Some(value)
    };
    if command == 0x2F {
        number("item");
        // A ground-targeted scroll has x, y, z instead of a target serial.
        if text.split_ascii_whitespace().count() == 2 {
            number("target");
        }
    } else {
        let id = number("spell");
        if command == 0x27 {
            number("spellbook");
        }
        if let Some(name) = id.and_then(|id| id.try_into().ok()).and_then(spells::name) {
            f.label("spell", name);
        }
    }
    Ok(())
}

fn create(f: &mut Fields, opcode: u8) -> Result<()> {
    layout!(
        f,
        marker: u32,
        reserved: u32,
        login_count: u8,
        name: fixed(30),
        padding: skip(2),
        client_flags: client_mask,
        client_type: u32,
        reserved2: u32,
        profession: u8,
        padding2: skip(15),
        race_gender: u8,
        strength: u8,
        dexterity: u8,
        intelligence: u8
    );
    let count = if opcode == Opcode::CREATE_CHARACTER {
        4
    } else {
        3
    };
    f.list("skills", count, |f| {
        layout!(f, id: u8, value: u8);
        Ok(())
    })?;
    layout!(
        f,
        skin_hue: hue,
        hair: u16,
        hair_hue: hue,
        beard: u16,
        beard_hue: hue,
        city: u16,
        slot: u32,
        client_ip: ipv4,
        shirt_hue: hue,
        pants_hue: hue
    );
    Ok(())
}

fn create_enhanced(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        marker: u32,
        slot: u32,
        name: fixed(30),
        reserved: reserved(30),
        profession: u8,
        city: u8,
        gender: u8,
        race: u8,
        strength: u8,
        dexterity: u8,
        intelligence: u8,
        skin_hue: hue,
        flags: client_mask,
        unknown: u32
    );
    f.list("skills", 4, |f| {
        layout!(f, id: u8, value: u8);
        Ok(())
    })?;
    f.skip("padding", 25)?;
    f.records("appearance", 5, |f| {
        layout!(f, layer: u8, hue: hue, graphic: u16);
        Ok(())
    })
}

fn metrics(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        metrics_marker: marker(1),
        instance: u32,
        os_major: u32,
        os_minor: u32,
        os_revision: u32,
        cpu_vendor: u8,
        cpu_family: u32,
        cpu_model: u32,
        cpu_speed: u32,
        cpu_count: u8,
        memory: u32,
        screen_width: u32,
        screen_height: u32,
        screen_depth: u32,
        directx_major: u16,
        directx_minor: u16,
        graphics_card: text(128, Text::Little),
        vendor: u32,
        device: u32,
        video_memory: u32,
        distribution: u8,
        running: u8,
        installed: u8,
        partial: u8,
        language: text(8, Text::Little),
        reserved: reserved(64)
    );
    Ok(())
}

fn crash(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        major: u8,
        minor: u8,
        build: u8,
        revision: u8,
        x: u16,
        y: u16,
        z: i8,
        map: u8,
        account: fixed(32),
        character: fixed(32),
        address: fixed(15),
        reserved: u32,
        exception: u32,
        process: fixed(100),
        report: fixed(100),
        terminator: u8,
        offset: u32
    );
    let count = f.count("count", 1, "frames")?;
    f.list("frames", count, |f| {
        f.u32("address")?;
        Ok(())
    })
}
