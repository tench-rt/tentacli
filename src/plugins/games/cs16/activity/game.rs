use super::super::opcodes::UserMessage as Msg;
use super::*;

// Observer_SetMode reports the actual camera, which can differ from
// the requested one when the server has no eligible player to follow.
fn spectator_view(token: &str) -> Option<&'static str> {
    Some(match token {
        "#Spec_Mode1" => "Chase camera",
        "#Spec_Mode2" => "Free chase camera",
        "#Spec_Mode3" => "Free camera",
        "#Spec_Mode4" => "First person",
        "#Spec_Mode5" => "Map overview",
        "#Spec_Mode6" => "Map following a player",
        "#Spec_NoTarget" => "No player to follow",
        _ => return None,
    })
}

pub(super) fn collect(name: &str, item: &Record<'_>, out: &mut PacketActivity) {
    let row = item.row;
    let label = item.label();
    if let Some(phrase) = row["radio"].as_str() {
        let field = if name == Msg::SEND_AUDIO {
            "sentence".to_owned()
        } else if row["player_id"].is_number()
            && let Some(last) = row["arguments"]
                .as_array()
                .and_then(|a| a.len().checked_sub(1))
        {
            format!("arguments/{last}")
        } else {
            "token".to_owned()
        };
        out.events.push(item.radio(phrase, &field));
        return;
    }
    if let Some(action) = row["bomb_event"].as_str() {
        let field = match name {
            Msg::BOMB_DROP => "planted",
            Msg::SEND_AUDIO => "sentence",
            Msg::SCENARIO => "sprite",
            _ => "token",
        };
        let mut event = item.event("BOMB", format!("C4 {action}"), field);
        event.details = &[
            ("Action", "bomb_event"),
            ("Position", "position"),
            ("Team", "team"),
        ];
        out.events.push(event);
    }
    if let Some(result) = row["round_event"].as_str() {
        let field = if name == Msg::SEND_AUDIO {
            "sentence"
        } else {
            "token"
        };
        out.events.push(item.event("ROUND", result, field));
        return;
    }
    let event = match name {
        Msg::DEATH_MSG if row["infection"] == true => {
            let target = row["victim_name"].as_str().unwrap_or_default();
            let source = row["killer_name"].as_str().unwrap_or("World");
            let mut event = item.event(
                "INFECTION",
                format!("{source} → {target} · infection"),
                "weapon",
            );
            event.details = &[("Source", "killer_name"), ("Target", "victim_name")];
            event
        }
        Msg::DEATH_MSG => {
            let victim = row["victim_name"].as_str().unwrap_or_default();
            let killer = row["killer_name"].as_str().unwrap_or("World");
            let weapon = row["weapon"].as_str().unwrap_or_default();
            let headshot = if row["headshot"] == 1 {
                " · headshot"
            } else {
                ""
            };
            let mut event = item.event(
                "KILL",
                format!("{killer} → {victim} · {weapon}{headshot}"),
                "victim",
            );
            event.details = &[
                ("Killer", "killer_name"),
                ("Victim", "victim_name"),
                ("Weapon", "weapon"),
                ("Headshot", "headshot"),
                ("Assist", "assistant_name"),
            ];
            event
        }
        Msg::HLTV if row["round_start"] == true => item.event("ROUND", "New round", "value"),
        Msg::HLTV if row["health"].is_number() => {
            let mut event =
                item.event("HEALTH", format!("{label} · {} HP", row["health"]), "value");
            if let Some(&id) = event.objects.first() {
                event.group_by("HEALTH", id, label.into(), None);
            }
            event
        }
        Msg::HLTV if row["fov"].is_number() => {
            item.detail("VIEW", format!("{label} · {}°", row["fov"]), "value")
        }
        Msg::ROUND_TIME => item.event(
            "CLOCK",
            format!("{} s remaining", row["seconds"]),
            "seconds",
        ),
        Msg::TEAM_SCORE => item.event("SCORE", format!("{label} · {} rounds", row["wins"]), "wins"),
        Msg::TEAM_INFO => item.event(
            "TEAM",
            format!("{label} · {}", row["team"].as_str().unwrap_or_default()),
            "team",
        ),
        Msg::SCORE_INFO => item.detail(
            "SCORE",
            format!("{label} · {} frags, {} deaths", row["frags"], row["deaths"]),
            "frags",
        ),
        Msg::SCORE_ATTRIB if row["carrier_changed"] == true => {
            item.event("BOMB", format!("{label} carries C4"), "flags")
        }
        Msg::SCORE_ATTRIB => item.detail(
            "STATUS",
            format!(
                "{label} · {}",
                if row["dead"] == true { "dead" } else { "alive" }
            ),
            "flags",
        ),
        Msg::BOMB_DROP => return,
        Msg::BOMB_PICKUP => {
            let mut event = item.event("BOMB", "C4 radar marker cleared", "");
            event.object_only = true;
            event
        }
        Msg::HOSTAGE_POS => {
            let text = format!(
                "Hostage {} · {}",
                row["number"],
                position(row).unwrap_or_default()
            );
            let mut event = item.event("HOSTAGE", text, "number");
            if row["appeared"] == true {
                event.transition = ActivityTransition::Appeared;
            } else if let Some(&id) = event.objects.first() {
                event.group_by(
                    "HOSTAGE",
                    id,
                    format!("Hostage {}", row["number"]),
                    position(row),
                );
            }
            event
        }
        Msg::HOSTAGE_K => {
            let mut event = item.event(
                "HOSTAGE",
                format!("Hostage {} left radar", row["number"]),
                "number",
            );
            event.transition = ActivityTransition::LeftView;
            event
        }
        Msg::SAY_TEXT | Msg::TEXT_MSG | Msg::SEND_AUDIO => {
            if row["bomb_object_id"].is_number() {
                return;
            }
            let key = match name {
                Msg::SAY_TEXT => "text",
                Msg::TEXT_MSG => "token",
                _ => "sentence",
            };
            let text = row[key].as_str().unwrap_or_default();
            if let Some(reason) = row["team_restriction"].as_str() {
                out.events.push(item.event("TEAM", reason, key));
                return;
            }
            if name == Msg::TEXT_MSG
                && let Some(mode) = spectator_view(text.trim())
            {
                out.events.push(item.event("CAMERA", mode, key));
                return;
            }
            let args = row["arguments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            let text = match (name, text.trim(), args.is_empty()) {
                (Msg::TEXT_MSG, "#Game_connected", false) => format!("{args} connected"),
                (Msg::TEXT_MSG, "#Game_disconnected", false) => format!("{args} disconnected"),
                (Msg::TEXT_MSG, "#Game_join_ct", false) => {
                    format!("{args} joined the Counter-Terrorists")
                }
                (Msg::TEXT_MSG, "#Game_join_terrorist", false) => {
                    format!("{args} joined the Terrorists")
                }
                _ => format!("{text} {args}").trim().to_owned(),
            };
            let kind = match name {
                Msg::SAY_TEXT => "CHAT",
                Msg::TEXT_MSG => "MESSAGE",
                _ if row["player_id"] == 0 => "SOUND",
                _ => "RADIO",
            };
            item.event(kind, text, key)
        }
        Msg::HEALTH_INFO | Msg::SPEC_HEALTH2 => item.detail(
            "HEALTH",
            format!("{label} · {} HP", row["health"]),
            "health",
        ),
        Msg::ACCOUNT => item.detail("MONEY", format!("{label} · ${}", row["money"]), "money"),
        Msg::LOCATION => item.detail(
            "LOCATION",
            format!("{label} · {}", row["location"].as_str().unwrap_or_default()),
            "location",
        ),
        Msg::RADAR => item.detail(
            "RADAR",
            format!("{label} · {}", position(row).unwrap_or_default()),
            "origin/0",
        ),
        Msg::SPECTATOR => item.detail(
            "SPECTATOR",
            format!("{label} · spectator {}", row["spectator"]),
            "spectator",
        ),
        Msg::BOT_VOICE => item.detail(
            "VOICE",
            format!("{label} · voice {}", row["speaking"]),
            "speaking",
        ),
        Msg::CL_CORPSE => item.detail(
            "CORPSE",
            format!("{label} · {}", row["model"].as_str().unwrap_or_default()),
            "player_id",
        ),
        Msg::DAMAGE if row["health"] == 0 && row["armor"] == 0 => return,
        Msg::BRASS => item.detail("EFFECT", format!("{label} · ejected shell"), "entity_id"),
        Msg::STATUS_TEXT => {
            out.events.extend(item.hud());
            return;
        }
        Msg::HUD_TEXT_PRO | Msg::HUD_TEXT_ARGS => {
            item.event("MESSAGE", row["text"].as_str().unwrap_or_default(), "text")
        }
        Msg::DAMAGE => item.event(
            "DAMAGE",
            format!("HUD · {} HP, {} armor", row["health"], row["armor"]),
            "health",
        ),
        Msg::WEAP_PICKUP | Msg::CUR_WEAPON => {
            let weapon = row["weapon"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Weapon {}", row["weapon_id"]));
            item.event("WEAPON", weapon, "weapon_id")
        }
        Msg::AMMO_PICKUP => item.event("PICKUP", format!("Ammo +{}", row["amount"]), "amount"),
        Msg::ITEM_PICKUP => item.event("PICKUP", row["item"].as_str().unwrap_or_default(), "item"),
        Msg::AMMO_X if row["reserve"] == 0 => return,
        Msg::AMMO_X => item.event(
            "AMMO",
            format!("Pool {} · {}", row["pool"], row["reserve"]),
            "reserve",
        ),
        Msg::MONEY => item.event("MONEY", format!("HUD · ${}", row["dollars"]), "dollars"),
        Msg::RELOAD_SOUND => item.event("RELOAD", "Reload sound", "sound_selector"),
        Msg::ARMOR_TYPE => item.event(
            "EQUIPMENT",
            if row["helmet"] == 0 {
                "Kevlar"
            } else {
                "Kevlar and helmet"
            },
            "helmet",
        ),
        Msg::FLASHLIGHT | Msg::NVGTOGGLE => {
            let device = if name == Msg::FLASHLIGHT {
                "Flashlight"
            } else {
                "Night vision"
            };
            let state = if row["enabled"] == 0 { "off" } else { "on" };
            item.event("EQUIPMENT", format!("{device} {state}"), "enabled")
        }
        Msg::BAR_TIME | Msg::BAR_TIME2 => {
            // A progress bar is shared by several actions. The duration
            // alone cannot establish that the player is defusing C4.
            let text = if row["seconds"] == 0 {
                "Progress cleared".to_owned()
            } else {
                format!("Progress bar · {} s", row["seconds"])
            };
            item.event("PROGRESS", text, "seconds")
        }
        Msg::SPEC_HEALTH => item.event(
            "HEALTH",
            format!("Spectator target · {} HP", row["health"]),
            "health",
        ),
        Msg::SCREEN_SHAKE => item.event("EFFECT", "Screen shake", "amplitude"),
        Msg::SCREEN_FADE => item.event("EFFECT", "Screen fade", "duration"),
        // HUD setup, visibility toggles and catalog traffic have no
        // independent world action. Keep them out of the round timeline.
        Msg::INIT_HUD
        | Msg::REQ_STATE
        | Msg::VOICE_MASK
        | Msg::BOT_PROGRESS
        | Msg::BUY_CLOSE
        | Msg::SHOW_MENU
        | Msg::VGUIMENU
        | Msg::BLINK_ACCT
        | Msg::FOG
        | Msg::ADSTOP
        | Msg::SCENARIO
        | Msg::RECEIVE_W
        | Msg::RESET_HUD
        | Msg::WEAPON_LIST
        | Msg::SERVER_NAME
        | Msg::MOTD
        | Msg::VIEW_MODE
        | Msg::SET_FOV
        | Msg::GAME_MODE
        | Msg::GAME_TITLE
        | Msg::HIDE_WEAPON
        | Msg::SHADOW_IDX
        | Msg::FORCE_CAM
        | Msg::ALLOW_SPEC
        | Msg::SHOW_TIMER
        | Msg::HLTV
        | Msg::FLASH_BAT
        | Msg::TRAIN
        | Msg::CROSSHAIR
        | Msg::LOGO
        | Msg::BATTERY
        | Msg::HEALTH
        | Msg::ITEM_STATUS
        | Msg::STATUS_ICON
        | Msg::STATUS_VALUE
        | Msg::GEIGER => return,
        _ => {
            let mut event = item.event("GAME", name, item.first_field());
            // Unrecognized extensions retain the registration name. Do
            // not combine unrelated mod messages into a single group.
            if let Some(&id) = event.objects.first() {
                event.group_by("GAME", id, name.into(), None);
            }
            event
        }
    };
    out.events.push(event);
}
