use super::{Config, Fields, Opcode, Text, dialogs, items, messages};
use anyhow::{Result, ensure};

pub(super) fn inspect(f: &mut Fields, opcode: u8, config: &Config) -> Result<bool> {
    let version = config.game.version;
    match opcode {
        Opcode::ASCII_SPEECH => layout!(f, action: u8, data: tail),
        Opcode::CLIENT_VERSION => {
            if f.has("version") {
                f.remainder_text("version", Text::Utf8)?;
            }
        }
        Opcode::LOGOUT_ACK => layout!(f, status: boolean),
        Opcode::HEALTH_BAR_UPDATE => {
            if f.has("serial") {
                f.u32("serial")?;
                let count = f.u16("count")?;
                f.list("bars", count.into(), |f| {
                    layout!(f, kind: u16, value: u8);
                    Ok(())
                })?;
            }
        }
        Opcode::WORLD_ITEM => items::world_item(f)?,
        Opcode::MOVE_REJECT => layout!(f, sequence: u8, x: u16, y: u16, direction: u8, z: i8),
        Opcode::MOVE_ACK => layout!(f, sequence: u8, notoriety: u8),
        Opcode::DRAG_ANIMATION => {
            layout!(
                f,
                graphic: u16,
                offset: i8,
                hue: u16,
                amount: u16,
                source: u32,
                source_x: u16,
                source_y: u16,
                source_z: i8,
                target: u32,
                target_x: u16,
                target_y: u16,
                target_z: i8
            )
        }
        Opcode::OPEN_CONTAINER => {
            layout!(f, serial: u32, gump: u16);
            if f.has("container_type") {
                f.u16("container_type")?;
            }
        }
        Opcode::KICK_PLAYER
        | Opcode::DROP_FAILED
        | Opcode::BLOOD
        | Opcode::ATTACK_ACCEPTED
        | Opcode::REMOVE_WAYPOINT => layout!(f, serial: u32),
        Opcode::HELP_QUEUE_REQUEST => {
            layout!(
                f,
                queue_header: u32,
                id: u32,
                customer: u32,
                serial: u32,
                flags: mask(4, &[]),
                reserved: u16,
                region: text16,
                call_seconds: u32,
                map: u16,
                x: i32,
                y: i32,
                z: i32,
                volume: i32,
                rank: i32,
                reference: i32,
                kind: u32
            )
        }
        Opcode::LIFT_REJECT | Opcode::DELETE_CHARACTER_ERROR => layout!(f, reason: u8),
        Opcode::DROP_ACCEPTED | Opcode::ENABLE_INVALID_MAP => {}
        Opcode::GOD_MODE | Opcode::PAUSE => layout!(f, enabled: boolean),
        Opcode::SWING => layout!(f, reserved: u8, attacker: u32, defender: u32),
        Opcode::ATTACK_ENDED => {
            if f.has("owner") {
                f.u32("owner")?;
                let count = f.u8("count")?;
                f.list("pets", count.into(), |f| {
                    layout!(f, serial: u32, flags: mask(1, &[]));
                    Ok(())
                })?;
            }
        }
        Opcode::PATHFIND => layout!(f, x: u16, y: u16, z: i16),
        Opcode::VENDOR_BUY | Opcode::BUY_LIST | Opcode::SELL_LIST => items::vendor(f, opcode)?,
        Opcode::WEATHER => layout!(f, kind: u8, intensity: u8, temperature: i8),
        Opcode::ANIMATION => {
            layout!(
                f,
                serial: u32,
                action: u16,
                frames: u16,
                repeats: u16,
                reverse: boolean,
                repeat: boolean
            );
            // ClassicUO adds (steps + 1) base intervals to the initial 80 ms.
            let steps = u32::from(f.u8("frame_delay_steps")?);
            f.derived_from(
                "classicuo_frame_interval_ms",
                "frame_delay_steps",
                (steps + 2) * 80,
            );
        }
        Opcode::EFFECT | Opcode::HUED_EFFECT | Opcode::PARTICLE_EFFECT => effect(f, opcode)?,
        Opcode::OPEN_MENU => dialogs::menu(f)?,
        Opcode::CHANGE_CHARACTER | Opcode::CHARACTER_LIST_UPDATE => {
            f.u8("count")?;
            if opcode == Opcode::CHANGE_CHARACTER {
                f.u8("reserved")?;
            }
            // Some shards return the occupied count followed by all slots.
            f.records("slots", 60, |f| {
                layout!(f, name: fixed(30), password: secret(30));
                Ok(())
            })?;
        }
        Opcode::PAPERDOLL => layout!(f, serial: u32, title: fixed(60), flags: u8),
        Opcode::CORPSE_EQUIPMENT => {
            f.u32("serial")?;
            f.until_zero("equipment", 1, |f| {
                layout!(f, layer: u8, serial: u32);
                Ok(())
            })?;
        }
        Opcode::SIGN_GUMP => layout!(f, serial: u32, gump: u16, text: text16, caption: text16),
        Opcode::DISPLAY_MAP | Opcode::MAP_DISPLAY => {
            layout!(
                f,
                serial: u32,
                graphic: u16,
                left: u16,
                top: u16,
                right: u16,
                bottom: u16,
                width: u16,
                height: u16
            );
            if opcode == Opcode::MAP_DISPLAY {
                f.u16("map")?;
            }
        }
        Opcode::MOVE_PLAYER => layout!(f, direction: u8),
        Opcode::MOBILE_NAME => layout!(f, serial: u32, name: remainder_text(Text::Utf8)),
        Opcode::MULTI_PLACEMENT => {
            layout!(
                f,
                kind: u8,
                cursor: u32,
                flags: u8,
                reserved: reserved(11),
                multi: u16,
                offset_x: i16,
                offset_y: i16,
                offset_z: i16
            );
            if f.has("hue") {
                layout!(f, hue: u16, padding: skip(2));
            }
        }
        Opcode::OPEN_URL => layout!(f, url: remainder_text(Text::Utf8)),
        Opcode::TIP => layout!(f, kind: u8, id: u32, message: text16),
        Opcode::TEXT_ENTRY => {
            layout!(
                f,
                serial: u32,
                parent: u8,
                button: u8,
                text: text16,
                cancel: boolean,
                style: u8,
                limit: u32,
                description: text16
            )
        }
        Opcode::DEATH_ANIMATION => layout!(f, serial: u32, corpse: u32, reserved: u32),
        Opcode::DISPLAY_GUMP | Opcode::COMPRESSED_GUMP => dialogs::gump(f, opcode)?,
        Opcode::CHAT_MESSAGE => messages::chat(f)?,
        Opcode::OBJECT_HELP => {
            layout!(f, serial: u32, text: terminated(Text::Big));
            if f.has("terminator") {
                f.u16("terminator")?;
            }
        }
        Opcode::QUEST_ARROW => {
            layout!(f, active: boolean, x: u16, y: u16);
            if f.has("serial") {
                f.u32("serial")?;
            }
        }
        Opcode::SEMIVISIBLE => layout!(f, serial: u32, intensity: u8),
        Opcode::HELP_QUEUE_COUNT => layout!(f, reserved: u16, count: u32),
        Opcode::LOCALIZED_AFFIX => messages::affix(f)?,
        Opcode::MOBILE_MOVING_NEW | Opcode::MOBILE_INCOMING_NEW | Opcode::MOBILE_INCOMING => {
            items::mobile(f, opcode, version)?;
        }
        Opcode::OBJECT_PROPERTIES => items::properties(f)?,
        Opcode::CUSTOM_HOUSE => dialogs::house(f)?,
        Opcode::CHARACTER_TRANSFER => messages::transfer(f)?,
        Opcode::MOBILE_STATUS_CHANGE => {
            f.u32("serial")?;
            if f.u8("status")? == 1 {
                f.u32("attacker")?;
            }
        }
        Opcode::BUFF => buff(f)?,
        Opcode::KR_ENCRYPTION_RESPONSE => {
            // The KR negotiation is only inspected. Keep key material out of all views.
            for name in ["first", "second", "third", "fourth"] {
                if name == "fourth" {
                    f.u32("reserved")?;
                }
                let length = f.u32(&format!("{name}_length"))?;
                f.secret(name, length as usize)?;
            }
        }
        Opcode::WAYPOINT => layout!(
            f,
            serial: u32,
            x: u16,
            y: u16,
            z: i8,
            map: u8,
            kind: u16,
            ignore_object: bool_field(2),
            localized_text_id: u32,
            name: remainder_text(Text::Little)
        ),
        Opcode::BOAT_MOVEMENT => items::boat(f)?,
        Opcode::PACKET_LIST => items::packet_list(f, version)?,
        Opcode::LOGIN_DELAY => {
            let delay = u16::from(f.u8("delay_steps")?);
            f.derived_from(
                "minimum_seconds",
                "delay_steps",
                delay.saturating_sub(1) * 10,
            );
            f.derived_from("maximum_seconds", "delay_steps", delay * 10);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn effect(f: &mut Fields, opcode: u8) -> Result<()> {
    layout!(
        f,
        kind: u8,
        source: serial,
        target: serial,
        graphic: u16,
        source_x: u16,
        source_y: u16,
        source_z: i8,
        target_x: u16,
        target_y: u16,
        target_z: i8,
        speed: u8,
        duration_ticks: u8,
        reserved: u16,
        fixed_direction: boolean,
        explode: boolean
    );
    if opcode != Opcode::EFFECT {
        layout!(f, hue: u32, render_mode: u32);
    }
    if opcode == Opcode::PARTICLE_EFFECT {
        layout!(
            f,
            effect: u16,
            explosion: u16,
            explosion_sound: u16,
            serial: u32,
            layer: u8,
            unknown: u16
        );
    }
    Ok(())
}

fn buff(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, icon: u16);
    let count = f.u16("count")?;
    if count == 0 {
        if f.has("source") {
            f.u32("source")?;
        }
        return Ok(());
    }
    f.list("effects", count.into(), |f| {
        layout!(
            f,
            source: u16,
            reserved: u16,
            icon: u16,
            queue_index: u16,
            flags: mask(4, &[]),
            duration_seconds: u16,
            padding: skip(3),
            title: u32,
            description: u32,
            extra: u32
        );
        for key in [
            "title_arguments",
            "description_arguments",
            "extra_arguments",
        ] {
            // ServUO pub57 omits the third argument block on single buffs.
            if key == "extra_arguments" && count == 1 && f.rest().is_empty() {
                break;
            }
            if f.bool_field(&format!("{key}_present"), 2)? != 0 {
                ensure!(f.rest().len() >= 2, "Missing buff arguments");
                if key == "title_arguments" && f.rest().starts_with(&[0, 0]) {
                    f.u16("separator")?;
                }
                f.terminated(key, Text::Little)?;
            }
        }
        Ok(())
    })
}
