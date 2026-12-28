use serde_json::Value;

use super::Opcode;

pub(super) fn player(row: &Value) -> String {
    if let Some(name) = row["player_name"]
        .as_str()
        .or_else(|| row["name"].as_str())
        .filter(|s| !s.is_empty())
    {
        return name.to_owned();
    }
    row["player"]
        .as_u64()
        .map(|slot| format!("Player {slot}"))
        .unwrap_or_else(|| "Local player".into())
}

pub(super) fn subject(row: &Value, id: u64) -> String {
    let name = ["object_name", "player_name", "object_type"]
        .iter()
        .find_map(|&key| row[key].as_str().filter(|s| !s.is_empty()))
        .unwrap_or("entity");
    format!("{name} #{id}")
}

pub(super) fn position(row: &Value) -> Option<String> {
    let (x, y) = (row["x"].as_f64()?, row["y"].as_f64()?);
    Some(match row["z"].as_f64() {
        Some(z) => format!("({x:.2}, {y:.2}, {z:.2})"),
        None => format!("({x:.2}, {y:.2})"),
    })
}

pub(super) fn vitals(row: &Value) -> String {
    format!(
        "HP {}/{} · MP {}/{}",
        row["hp"], row["max_hp"], row["mp"], row["max_mp"]
    )
}

type Summary = (&'static str, &'static str, String);

pub(super) fn describe(op: &str, row: &Value, outgoing: bool, meaning: &str) -> Summary {
    let event = &row["event"];
    let description = event["description"].as_str().unwrap_or(meaning);
    let id = row["uid"].as_u64().or_else(|| row["vendor_uid"].as_u64());
    let who = || id.map(|id| subject(row, id)).unwrap_or_else(|| player(row));
    let at = || {
        position(row)
            .map(|p| format!(" at {p}"))
            .unwrap_or_default()
    };
    let active = || if row["active"] == 0 { "off" } else { "on" };
    match op {
        Opcode::HELO if row.get("result").is_some() => (
            "REJECTED",
            "result",
            format!("Join rejected (code {})", row["result"]),
        ),
        Opcode::HELO => (
            "LOBBY",
            "player",
            format!("Lobby joined · slot {}", row["player"]),
        ),
        Opcode::JOIN if outgoing => (
            "JOIN_REQUEST",
            "name",
            format!("{} requested a slot", who()),
        ),
        Opcode::JOIN => (
            "PLAYER_JOINED",
            "name",
            format!("{} joined slot {}", who(), row["player"]),
        ),
        Opcode::PLYR => (
            "CHARACTER",
            "name",
            format!("{} · class {}", who(), row["class"]),
        ),
        Opcode::REDY => (
            "READY",
            "ready",
            format!(
                "{} · {}",
                who(),
                if row["ready"] == 0 {
                    "not ready"
                } else {
                    "ready"
                }
            ),
        ),
        Opcode::DISC => ("DISCONNECT", "player", format!("{} disconnected", who())),
        Opcode::KICK => (
            "KICK",
            "opcode_meaning",
            "Host kicked the local player".into(),
        ),
        Opcode::PAUS => ("PAUSE", "player", format!("{} paused the game", who())),
        Opcode::UNPS => ("RESUME", "player", format!("{} resumed the game", who())),
        Opcode::STRT => ("START", "game_key", description.into()),
        Opcode::RSTR => ("RESTART", "game_key", description.into()),
        Opcode::LVLR => (
            "RELOAD",
            "level",
            format!("Reloaded level {} · seed {}", row["level"], row["map_seed"]),
        ),
        Opcode::LVLC => (
            "LEVEL",
            "level",
            format!(
                "{}level {} · seed {}",
                if row["secret_level"] == 0 {
                    "Dungeon "
                } else {
                    "Secret "
                },
                row["level"],
                row["map_seed"]
            ),
        ),
        Opcode::MSGS if event["type"] == "party.exit_requested" => (
            "EXIT_REQUEST",
            "message",
            format!("{} requested the level exit", who()),
        ),
        Opcode::CMSG | Opcode::MSGS => (
            "CHAT",
            "message",
            row["message"]
                .as_str()
                .unwrap_or(meaning)
                .replace(['\r', '\n'], " "),
        ),
        Opcode::PMAP => (
            "MAP_PING",
            "tile_x",
            format!(
                "{} marked tile ({}, {})",
                who(),
                row["tile_x"],
                row["tile_y"]
            ),
        ),
        Opcode::WALC | Opcode::WALD | Opcode::WACD => {
            let (kind, action) = match op {
                Opcode::WALC => ("WALL_CREATED", "Wall created"),
                Opcode::WACD => ("WALL_DESTROYED", "Wall and ceiling destroyed"),
                _ => ("WALL_DESTROYED", "Wall destroyed"),
            };
            (
                kind,
                "tile_x",
                format!("{action} at tile ({}, {})", row["tile_x"], row["tile_y"]),
            )
        }
        Opcode::MAPT => (
            "TILE",
            "tile_x",
            format!(
                "Tile ({}, {}) · layer {}",
                row["tile_x"], row["tile_y"], row["layer"]
            ),
        ),
        Opcode::ENTU if row["launcher"].is_string() => {
            let tile = &row["launcher_tile"];
            (
                "TRAP",
                "uid",
                format!(
                    "{} ({}, {}) · {}",
                    row["launcher"].as_str().unwrap_or_default(),
                    tile["x"],
                    tile["y"],
                    who()
                ),
            )
        }
        Opcode::ENTU if row["entered_view"] == true => {
            ("APPEARED", "uid", format!("{}{}", who(), at()))
        }
        Opcode::ENTU if row["moved"] == true => ("MOVEMENT", "x", format!("{}{}", who(), at())),
        Opcode::ENTU => ("ENTITY", "uid", format!("{} updated{}", who(), at())),
        Opcode::ENTD if event["type"] == "breakable.destroyed" => {
            let loot = row["released_uids"]
                .as_array()
                .map(Vec::len)
                .unwrap_or_default();
            let drops = if loot > 0 {
                format!(" · {loot} drops")
            } else {
                String::new()
            };
            (
                "DESTROYED",
                "uid",
                format!("{} destroyed{}{drops}", who(), at()),
            )
        }
        Opcode::ENTD => ("REMOVED", "uid", format!("{} removed", who())),
        Opcode::ENTS if event["type"] == "monster.ally_state" => {
            let leader = row["leader_name"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| row["leader_slot"].as_u64().map(|s| format!("Player {s}")));
            match leader {
                Some(name) => ("RECRUIT", "value", format!("{} follows {name}", who())),
                None => (
                    "RELEASE",
                    "value",
                    format!("{} no longer follows a player", who()),
                ),
            }
        }
        Opcode::ENTS if event["type"] == "shrine.in_use" => {
            let actor = row["player_name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Player #{}", row["interacting_uid"]));
            ("SHRINE", "value", format!("{actor} using {}", who()))
        }
        Opcode::ENTS if event["type"] == "shrine.cooldown" => (
            "SHRINE",
            "value",
            format!("{} · cooldown {} s", who(), row["cooldown_seconds"]),
        ),
        Opcode::ENTS if event["type"] != "entity.skill_updated" => {
            ("STATE", "value", format!("{} · {description}", who()))
        }
        Opcode::ENTS | Opcode::ENFS => (
            "SKILL",
            "value",
            format!("{} · skill {} = {}", who(), row["skill"], row["value"]),
        ),
        Opcode::ENTA => (
            "APPEARANCE",
            "sprite",
            format!("{} · sprite {}", who(), row["sprite"]),
        ),
        Opcode::ENSF => (
            "STAT_FLAG",
            "value",
            format!("{} · stat flag {} = {}", who(), row["flag"], row["value"]),
        ),
        Opcode::ENTF => (
            "FLAG",
            "value",
            format!(
                "{} · {} = {}",
                who(),
                event["state"]["flag_name"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("flag {}", row["flag"])),
                row["value"]
            ),
        ),
        Opcode::ENTB | Opcode::BDYI => ("BODY_PART", "uid", format!("{} · {meaning}", who())),
        Opcode::SUMM => ("SUMMON", "uid", format!("{} summoned{}", who(), at())),
        Opcode::LEAD => ("RECRUIT", "uid", format!("{} joined the party", who())),
        Opcode::LDEL => ("RELEASE", "uid", format!("{} left the party", who())),
        Opcode::NPCI | Opcode::NPCU => (
            "FOLLOWER",
            "hp",
            format!("{} · HP {}/{}", who(), row["hp"], row["max_hp"]),
        ),
        Opcode::ENHP | Opcode::UPHP => {
            let change = event["state"]["hp_loss"].as_i64().unwrap_or_default();
            let kind = match change.signum() {
                1 => "DAMAGE",
                -1 => "HEAL",
                _ => "HEALTH",
            };
            let delta = if change != 0 {
                format!(" ({:+})", -change)
            } else {
                String::new()
            };
            (kind, "hp", format!("{} · HP {}{delta}", who(), row["hp"]))
        }
        Opcode::ATTR => ("ATTRIBUTES", "hp", format!("{} · {}", who(), vitals(row))),
        Opcode::UPMP => ("MANA", "mp", format!("{} · MP {}", who(), row["mp"])),
        Opcode::HNGR => (
            "HUNGER",
            "hunger",
            format!("{} · hunger {}", who(), row["hunger"]),
        ),
        Opcode::GOLD => ("GOLD", "gold", format!("{} · {} gold", who(), row["gold"])),
        Opcode::SKIL => (
            "SKILL",
            "proficiency_value",
            format!(
                "{} · proficiency {} = {}",
                who(),
                row["proficiency"],
                row["proficiency_value"]
            ),
        ),
        Opcode::UPEF | Opcode::EFFE => (
            "EFFECTS",
            "active_effects",
            format!("{} · effects {}", who(), row["active_effects"]),
        ),
        Opcode::UDIE => ("DIED", "killer_type", format!("{} died", who())),
        Opcode::SHLD => (
            "SHIELD",
            "active",
            format!("{} · shield {}", who(), active()),
        ),
        Opcode::SNEK => ("SNEAK", "active", format!("{} · sneak {}", who(), active())),
        Opcode::TELE => (
            "TELEPORT",
            "tile_x",
            format!("{} to tile ({}, {})", who(), row["tile_x"], row["tile_y"]),
        ),
        Opcode::GMOV | Opcode::PMOV => ("MOVEMENT", "x", format!("{} · {meaning}{}", who(), at())),
        Opcode::SNEL if row["station_uid"].is_number() => (
            "STATION",
            "sound",
            format!(
                "{} · {} #{}",
                who(),
                row["station_type"].as_str().unwrap_or("Station"),
                row["station_uid"]
            ),
        ),
        Opcode::SNDP | Opcode::SNEL if event.get("evidence_sound_id").is_some() => (
            "STATE",
            "sound",
            format!(
                "{} · {description}",
                subject(row, event["object_uid"].as_u64().unwrap_or_default())
            ),
        ),
        Opcode::SNDP | Opcode::SNEL | Opcode::SNDG | Opcode::SNDN => {
            let source = if id.is_some() {
                format!("{} · ", who())
            } else {
                String::new()
            };
            (
                "SOUND",
                "sound",
                format!("{source}{description} #{}{}", row["sound"], at()),
            )
        }
        Opcode::DAED => (
            "SHRINE",
            "uid",
            format!("{} activated · points to the floor exit", who()),
        ),
        Opcode::ASSO
        | Opcode::ASCL
        | Opcode::CAUO
        | Opcode::CAUC
        | Opcode::WRKO
        | Opcode::WRKC
        | Opcode::MBXO
        | Opcode::MBXC
        | Opcode::LKEY
        | Opcode::SIGN
        | Opcode::LEAF => ("INTERACTION", "uid", format!("{} · {description}", who())),
        Opcode::SHOP => (
            "SHOP",
            "shop_type",
            format!(
                "{} · {}",
                who(),
                row["shop_category"].as_str().unwrap_or("Shop opened")
            ),
        ),
        Opcode::SHPC => ("SHOP", "uid", format!("{} · shop closed", who())),
        Opcode::SHPI => {
            let name = row["item_name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Item {}", row["item_type"]));
            (
                "STOCK",
                "item_type",
                format!("{} · {name} × {}", who(), row["count"]),
            )
        }
        Opcode::SHPH => (
            "HOSTILITY",
            "wanted_level",
            format!(
                "Shopkeepers · wanted level {} · {} aggressions",
                row["wanted_level"], row["aggressions"]
            ),
        ),
        Opcode::ATTI | Opcode::GHOI => (
            "MOVEMENT",
            "x",
            format!("{} · {description}{}", who(), at()),
        ),
        Opcode::BREK | Opcode::BELI => ("LOOT", "uid", format!("{} · {description}", who())),
        Opcode::SPPE | Opcode::MAGB | Opcode::FOCI => {
            let detail = row["fragment_hint"]
                .as_str()
                .map(|name| format!(" · {name} fragments"))
                .unwrap_or_default();
            (
                "PARTICLE",
                "particle_sprite",
                format!(
                    "{} · {description} #{sprite}{detail}",
                    who(),
                    sprite = row["particle_sprite"]
                ),
            )
        }
        Opcode::MAGE | Opcode::SPPL | Opcode::SPGB | Opcode::SLEZ => {
            ("PARTICLE", "x", format!("{description}{}", at()))
        }
        Opcode::BUBL => (
            "DIALOGUE",
            "message",
            format!(
                "{} · {}",
                who(),
                row["message"].as_str().unwrap_or_default()
            ),
        ),
        Opcode::CALL if row["uid"] == 0 => (
            "CALLOUT",
            "command",
            format!(
                "{} · callout at ({}, {})",
                player(row),
                row["tile_x"],
                row["tile_y"]
            ),
        ),
        Opcode::CALL => (
            "CALLOUT",
            "uid",
            format!("{} · callout on {}", player(row), who()),
        ),
        Opcode::DMGG => (
            "DAMAGE",
            "damage",
            format!("{} · damage {}", who(), row["damage"]),
        ),
        Opcode::COMD | Opcode::GHFS => ("ACTION", "uid", format!("{} · {description}", who())),
        Opcode::CHST => ("CHEST", "uid", format!("{} opened", who())),
        Opcode::ITMU if !outgoing => (
            "ITEM_UPDATE",
            "item_type",
            format!("{} × {}", who(), row["count"]),
        ),
        Opcode::CITM | Opcode::ITEM | Opcode::ITEQ if !outgoing => {
            let item = event["item_name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("item {}", row["item_type"]));
            (
                "ITEM",
                "item_type",
                format!("{description} · {item} × {}", row["count"]),
            )
        }
        _ if outgoing => ("REQUEST", "player", description.into()),
        _ => ("GAME", "player", description.into()),
    }
}
