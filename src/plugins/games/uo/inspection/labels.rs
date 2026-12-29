use super::catalog::body_name;
use super::{View, masks};
use crate::plugins::games::uo::opcodes::Opcode;

#[rustfmt::skip]
pub const DIRECTIONS: &[&str] = &[
    "NORTH", "NORTH_EAST", "EAST", "SOUTH_EAST", "SOUTH", "SOUTH_WEST", "WEST", "NORTH_WEST",
];
pub(super) const MAPS: &[&str] = &[
    "Felucca", "Trammel", "Ilshenar", "Malas", "Tokuno", "Ter Mur",
];
#[rustfmt::skip]
pub const LAYERS: &[&str] = &[
    "Invalid", "OneHanded", "TwoHanded", "Shoes", "Pants", "Shirt", "Helm", "Gloves",
    "Ring", "Talisman", "Neck", "Hair", "Waist", "InnerTorso", "Bracelet", "Face",
    "FacialHair", "MiddleTorso", "Earrings", "Arms", "Cloak", "Backpack", "OuterTorso",
    "OuterLegs", "InnerLegs", "Mount", "ShopBuy", "ShopResale", "ShopSell", "Bank",
];
pub const LOCKS: &[&str] = &["Up", "Down", "Locked"];
#[rustfmt::skip]
pub const SKILLS: &[&str] = &[
    "Alchemy", "Anatomy", "Animal Lore", "Item Identification", "Arms Lore", "Parrying",
    "Begging", "Blacksmithy", "Bowcraft and Fletching", "Peacemaking", "Camping",
    "Carpentry", "Cartography", "Cooking", "Detect Hidden", "Discordance",
    "Evaluating Intelligence", "Healing", "Fishing", "Forensic Evaluation", "Herding",
    "Hiding", "Provocation", "Inscription", "Lockpicking", "Magery", "Resisting Spells",
    "Tactics", "Snooping", "Musicianship", "Poisoning", "Archery", "Spirit Speak",
    "Stealing", "Tailoring", "Animal Taming", "Taste Identification", "Tinkering",
    "Tracking", "Veterinary", "Swordsmanship", "Mace Fighting", "Fencing", "Wrestling",
    "Lumberjacking", "Mining", "Meditation", "Stealth", "Remove Trap", "Necromancy",
    "Focus", "Chivalry", "Bushido", "Ninjitsu", "Spellweaving", "Mysticism", "Imbuing", "Throwing",
];

pub fn speech(kind: u32) -> Option<&'static str> {
    Some(match kind {
        0 => "Regular",
        1 => "System",
        2 => "Emote",
        6 => "Label",
        7 => "Focus",
        8 => "Whisper",
        9 => "Yell",
        10 => "Spell",
        13 => "Guild",
        14 => "Alliance",
        15 => "Command",
        0xC0 => "Encoded",
        _ => return None,
    })
}

pub fn grid_index(index: u8) -> &'static str {
    match index {
        0..=124 => "Enhanced Client container slot (zero-based)",
        255 => "Unassigned container slot on ServUO",
        _ => "Outside the standard ServUO container grid",
    }
}

pub fn font(opcode: u8, id: u16) -> Option<String> {
    match opcode {
        Opcode::ASCII_MESSAGE | Opcode::ASCII_SPEECH if id < 10 => {
            Some(format!("ASCII font {id} (fonts.mul)"))
        }
        Opcode::UNICODE_MESSAGE
        | Opcode::UNICODE_SPEECH
        | Opcode::LOCALIZED_MESSAGE
        | Opcode::LOCALIZED_AFFIX => match id {
            0 => Some("Unicode font (unifont.mul)".into()),
            1..=19 => Some(format!("Unicode font (unifont{id}.mul)")),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn mobile(row: &mut View, version: [u8; 4]) {
    if let Some(id) = row.id("body") {
        if let Some(name) = body_name(id) {
            row.add("body", "body_name", name);
        }
        if let Some(kind) = row.catalog.kind(id) {
            row.add("body", "object_type", kind);
        }
    }
    direction(row);
    mobile_flags(row, version);
}

pub(super) fn mobile_flags(row: &mut View, version: [u8; 4]) {
    let status = if version >= [7, 0, 0, 0] {
        "FLYING"
    } else {
        "POISONED"
    };
    row.mask(
        "flags",
        &[
            (1, "PARALYZED"),
            (2, "FEMALE"),
            (4, status),
            (8, "YELLOW_HEALTH_BAR"),
            (16, "IGNORE_MOBILES"),
            (64, "WAR_MODE"),
            (128, "HIDDEN"),
        ],
    );
}

fn compass(row: &mut View, key: &str) {
    if let Some(value) = row.number(key)
        && let Some(&label) = DIRECTIONS.get(value as usize)
    {
        row.fields[key] = label.into();
    }
}

fn direction(row: &mut View) {
    if let Some(value) = row.number("direction")
        && value & 0x78 == 0
    {
        row.add("direction", "running", value & 0x80 != 0);
        row.fields["direction"] = DIRECTIONS[(value & 7) as usize].into();
        let path = format!("{}direction", row.prefix);
        if let Some(span) = row.offsets.get(&path) {
            let start = span.offset * 8;
            row.bits.insert(path, start + 5..start + 8);
            row.bits
                .insert(format!("{}running", row.prefix), start..start + 1);
        }
    }
}

// 0xDF removal keeps the icon ID but omits the localized title.
// Keep unused and unidentified IDs empty so custom icons stay numeric.
#[rustfmt::skip]
const BUFF_ICONS: [&str; 201] = [
    /* 1000 */ "", "Dismount Prevention", "No Rearm", "", "",
    /* 1005 */ "Night Sight", "Death Strike", "Evil Omen", "Honored (Debuff)", "Achieve Perfection",
    /* 1010 */ "Divine Fury", "Enemy of One", "Hiding / Stealth", "Active Meditation",
               "Blood Oath (Caster)",
    /* 1015 */ "Blood Oath (Curse)", "Corpse Skin", "Mind Rot", "Pain Spike", "Strangle",
    /* 1020 */ "Gift of Renewal", "Attune Weapon", "Thunderstorm", "Essence of Wind",
               "Ethereal Voyage",
    /* 1025 */ "Gift of Life", "Arcane Empowerment", "Mortal Strike", "Reactive Armor",
               "Protection",
    /* 1030 */ "Arch Protection", "Magic Reflection", "Incognito", "Disguised", "Animal Form",
    /* 1035 */ "Polymorph", "Invisibility", "Paralyze", "Poison", "Bleed",
    /* 1040 */ "Clumsy", "Feeble Mind", "Weaken", "Curse", "Mass Curse",
    /* 1045 */ "Agility", "Cunning", "Strength", "Bless", "Sleep",
    /* 1050 */ "Stone Form", "Spell Plague", "Berserk", "Mass Sleep", "Fly",
    /* 1055 */ "Inspire", "Invigorate", "Resilience", "Perseverance", "Tribulation (Target)",
    /* 1060 */ "Despair (Target)", "", "Fish Pie", "Hit Lower Attack", "Hit Lower Defense",
    /* 1065 */ "Dual Wield", "Block", "Defense Mastery", "Despair (Caster)", "Healing",
    /* 1070 */ "Spell Focusing (Buff)", "Spell Focusing (Debuff)", "Rage Focusing (Debuff)",
               "Rage Focusing (Buff)", "Warding",
    /* 1075 */ "Tribulation (Caster)", "Force Arrow", "Disarm", "Surge", "Feint",
    /* 1080 */ "Talon Strike", "Psychic Attack", "Consecrate Weapon", "Grapes of Wrath",
               "Enemy of One (Debuff)",
    /* 1085 */ "Horrific Beast", "Lich Form", "Vampiric Embrace", "Curse Weapon", "Reaper Form",
    /* 1090 */ "Immolating Weapon", "Enchant", "Honorable Execution", "Confidence", "Evasion",
    /* 1095 */ "Counter Attack", "Lightning Strike", "Momentum Strike", "Orange Petals",
               "Rose of Trinsic",
    /* 1100 */ "Poison Immunity", "Veterinary", "Perfection", "Honored", "Mana Phase",
    /* 1105 */ "Fan Dancer Fan Fire", "Rage", "Webbing", "Medusa Stone", "True Fear",
    /* 1110 */ "Aura of Nausea", "Howl of Cacophony", "Gaze of Despair",
               "Hiryu Physical Resistance", "Rune Beetle Corruption",
    /* 1115 */ "Bloodworm Anemia", "Rotworm Blood Disease", "Skill Use Delay", "Faction Stat Loss",
               "Heat of Battle",
    /* 1120 */ "Criminal", "Armor Pierce", "Splintering Effect", "Swing Speed Debuff",
               "Wraith Form",
    /* 1125 */ "", "City Trade Deal", "Humility (Debuff)", "Spirituality", "Humility",
    /* 1130 */ "Rampage", "Stagger", "Toughness", "Thrust", "Pierce",
    /* 1135 */ "Playing the Odds", "Focused Eye", "Onslaught", "Elemental Fury",
               "Elemental Fury (Debuff)",
    /* 1140 */ "Called Shot", "Knockout", "Saving Throw", "Conduit", "Ethereal Burst",
    /* 1145 */ "Mystic Weapon", "Mana Shield", "Anticipate Hit", "Warcry", "Shadow",
    /* 1150 */ "White Tiger Form", "Bodyguard", "Heightened Senses", "Tolerance", "Death Ray",
    /* 1155 */ "Death Ray (Debuff)", "Intuition", "Enchanted Summoning", "Shield Bash",
               "Whispering",
    /* 1160 */ "Combat Training", "Injected Strike (Debuff)", "Injected Strike", "",
               "Playing the Odds (Debuff)",
    /* 1165 */ "Dragon Turtle (Debuff)", "Boarding", "Potency", "Thrust (Debuff)", "Fists of Fury",
    /* 1170 */ "Barrab Hemolymph Concentrate", "Jukari Burn Poultice", "Kurak Ambusher's Essence",
               "Barako Draft of Might", "Urali Trance Tonic",
    /* 1175 */ "Sakkhra Prophylaxis", "Sparks", "Swarm", "Bone Breaker", "",
    /* 1180 */ "Swarm Immunity", "Bone Breaker Immunity", "", "", "",
    /* 1185 */ "Feint (Debuff)", "Caddellite Infused", "Potion of Glorious Fortune",
               "Mystical Polymorph Totem", "",
    /* 1190 */ "Chalice of Pilfering", "Battle Lust", "Stamina Protection", "", "Nerve Strike",
    /* 1195 */ "", "", "Paralyze Immunity", "Honorable Execution (Debuff)", "Luck Statue",
    /* 1200 */ "Luck Accessory",
];

fn buff_icon(row: &mut View) {
    if let Some(index) = row.id("icon").and_then(|id| id.checked_sub(1000))
        && let Some(&name) = BUFF_ICONS.get(usize::from(index))
        && !name.is_empty()
    {
        row.add("icon", "icon_name", name);
    }
}

fn health_bar(bar: &mut View) {
    bar.label("kind", &["Unknown", "Poison", "YellowHealthBar"]);
    let Some(value) = bar.number("value") else {
        return;
    };
    let description = match bar.number("kind") {
        Some(1) if value == 0 => "No poison indicated.",
        Some(1) => "Poisoned. The value indicates poison severity.",
        Some(2) if value <= 1 => {
            bar.boolean("value");
            if value == 0 {
                "Yellow bar off. A yellow bar can indicate invulnerability."
            } else {
                "Yellow bar on. This can indicate invulnerability or a custom highlight."
            }
        }
        _ => return,
    };
    bar.info("value", "description", description);
}

#[rustfmt::skip]
const ANIMATIONS: &[&str] = &[
    "Attack", "Parry", "Block", "Die", "Impact", "Fidget", "Eat", "Emote",
    "Alert", "TakeOff", "Land", "Spell", "StartCombat", "EndCombat", "Pillage", "Spawn",
];

pub(super) fn animation(row: &mut View) {
    row.label("kind", ANIMATIONS);
    // ClassicUO selects an idle variant from the model and the last byte.
    // There is no global action enum across animation types.
    match row.number("kind") {
        Some(5) => {
            row.info(
                "action",
                "description",
                "Idle movement. ClassicUO ignores action.",
            );
            let Some(mode) = row.number("animation_mode") else {
                return;
            };
            let variant = match row.text("object_type") {
                Some("Animal") => ["Fidget1", "Fidget2", "Eat"][(mode % 3) as usize],
                Some("Monster" | "SeaMonster" | "Human") => {
                    ["Fidget1", "Fidget2"][(mode % 2) as usize]
                }
                _ => return,
            };
            row.add("animation_mode", "variant_name", variant);
        }
        Some(7) => row.label("action", &["Bow", "Salute"]),
        Some(11) => row.label("action", &["CastDirected", "CastArea", "CastArea"]),
        _ => {}
    }
}

fn effect(row: &mut View) {
    row.label("kind", &["Moving", "Lightning", "Location", "Fixed"]);
    // Lightning has its own lifetime. Other ClassicUO effects treat zero
    // as no timeout and count positive durations in 50 ms steps.
    if matches!(row.number("kind"), Some(0 | 2 | 3))
        && let Some(ticks) = row.number("duration_ticks")
    {
        if ticks == 0 {
            row.add(
                "duration_ticks",
                "duration_description",
                "No timeout in ClassicUO",
            );
        } else {
            row.add("duration_ticks", "classicuo_duration_ms", ticks * 50);
        }
    }
    if row.number("kind") == Some(2)
        && row.number("source") == Some(0)
        && row.number("target") == Some(0)
    {
        row.info(
            "kind_name",
            "description",
            "Effect at world coordinates. No source or target object.",
        );
    }
    if let Some(graphic) = row.id("graphic")
        && let Some(name) = row.catalog.item(graphic)
    {
        row.add("graphic", "graphic_name", name);
    }
    row.label(
        "render_mode",
        &[
            "Normal",
            "Multiply",
            "Screen",
            "ScreenMore",
            "ScreenLess",
            "NormalHalfTransparent",
            "ShadowBlue",
        ],
    );
}

pub(super) const LIGHTS: &[&str] = &[
    "ARCHED_WINDOW_EAST",
    "CIRCLE225",
    "CIRCLE150",
    "DOOR_SOUTH",
    "DOOR_EAST",
    "NORTH_BIG",
    "NORTH_EAST_BIG",
    "EAST_BIG",
    "WEST_BIG",
    "SOUTH_WEST_BIG",
    "SOUTH_BIG",
    "NORTH_SMALL",
    "NORTH_EAST_SMALL",
    "EAST_SMALL",
    "WEST_SMALL",
    "SOUTH_SMALL",
    "DECORATION_NORTH",
    "DECORATION_NORTH_EAST",
    "EAST_TINY",
    "DECORATION_WEST",
    "DECORATION_SOUTH_WEST",
    "SOUTH_TINY",
    "RECT_WINDOW_SOUTH_NO_RAY",
    "RECT_WINDOW_EAST_NO_RAY",
    "RECT_WINDOW_SOUTH",
    "RECT_WINDOW_EAST",
    "ARCHED_WINDOW_SOUTH_NO_RAY",
    "ARCHED_WINDOW_EAST_NO_RAY",
    "ARCHED_WINDOW_SOUTH",
    "CIRCLE300",
    "NORTH_WEST_BIG",
    "DARK_SOUTH_EAST",
    "DARK_SOUTH",
    "DARK_NORTH_WEST",
    "DARK_SOUTH_EAST2",
    "DARK_EAST",
    "DARK_CIRCLE300",
    "DOOR_OPEN_SOUTH",
    "DOOR_OPEN_EAST",
    "SQUARE_WINDOW_EAST",
    "SQUARE_WINDOW_EAST_NO_RAY",
    "SQUARE_WINDOW_SOUTH",
    "SQUARE_WINDOW_SOUTH_NO_RAY",
    "EMPTY",
    "SKINNY_WINDOW_SOUTH_NO_RAY",
    "SKINNY_WINDOW_EAST",
    "SKINNY_WINDOW_EAST_NO_RAY",
    "HOLE_SOUTH",
    "HOLE_EAST",
    "MOONGATE",
    "STRIPS",
    "SMALL_HOLE_SOUTH",
    "SMALL_HOLE_EAST",
    "NORTH_BIG2",
    "WEST_BIG2",
    "NORTH_WEST_BIG2",
];

fn percent(row: &mut View, field: &str, max: &str) {
    if let (Some(value), Some(limit)) = (row.number(field), row.number(max))
        && limit != 0
    {
        row.add(
            field,
            &format!("{field}_percent"),
            (value * 1000 / limit) as f64 / 10.0,
        );
    }
}

pub(super) fn packet(row: &mut View, opcode: u8) {
    for key in ["sound", "night_sound", "explosion_sound"] {
        if let Some(id) = row.id(key)
            && let Some(name) = row.catalog.sounds.get(&id)
        {
            row.add(key, &format!("{key}_name"), name.as_str());
        }
    }
    row.label(
        "notoriety",
        &[
            "Unknown",
            "Innocent",
            "Ally",
            "CanBeAttacked",
            "Criminal",
            "Enemy",
            "Murderer",
            "Invulnerable",
        ],
    );
    row.label("map", MAPS);
    row.label("layer", LAYERS);
    if let Some(kind) = row.number("message_type").and_then(speech) {
        row.add("message_type", "message_type_name", kind);
    }
    if let Some(name) = row.id("font").and_then(|id| font(opcode, id)) {
        row.add("font", "font_name", name);
    }

    match opcode {
        Opcode::MOBILE_STATUS | Opcode::MOBILE_ATTRIBUTES => {
            row.boolean("can_rename");
            row.each("stats", |stats| stats.boolean("female"));
            percent(row, "hits", "max_hits");
            percent(row, "stamina", "max_stamina");
            percent(row, "mana", "max_mana");
            row.label("race", &["Unknown", "Human", "Elf", "Gargoyle"]);
        }
        Opcode::UPDATE_HITS | Opcode::UPDATE_MANA | Opcode::UPDATE_STAMINA => {
            percent(row, "current", "maximum");
        }
        Opcode::MOVE_PLAYER | Opcode::MOVE_REJECT => direction(row),
        Opcode::SKILLS => {
            let delta = matches!(row.number("update_type"), Some(0xDF | 0xFF));
            row.each("skills", |skill| {
                if let Some(index) = skill
                    .number("id")
                    .and_then(|id| id.checked_sub(u32::from(!delta)))
                    && let Some(&name) = SKILLS.get(index as usize)
                {
                    skill.add("id", "skill_name", name);
                }
                skill.label("lock", LOCKS);
                for key in ["current", "base", "cap"] {
                    if let Some(n) = skill.number(key) {
                        skill.add(key, &format!("{key}_value"), n as f64 / 10.0);
                    }
                }
            });
        }
        Opcode::HEALTH_BAR | Opcode::HEALTH_BAR_UPDATE => {
            row.each("bars", health_bar);
        }
        Opcode::CHARACTER_LIST => {
            row.mask("flags", masks::CHARACTER_LIST);
            row.each("cities", |city| {
                city.label("map", MAPS);
                city.translate("description", "description_text", "");
            });
        }
        Opcode::PAPERDOLL => row.mask("flags", &[(1, "WAR_MODE"), (2, "CAN_LIFT")]),
        Opcode::LOCALIZED_AFFIX => row.mask("flags", &[(1, "PREPEND"), (2, "SYSTEM")]),
        Opcode::PLAY_SOUND => {
            if let Some(mode) = row.number("playback_mode")
                && let Some(&label) = ["QUIET_REPEAT", "PLAY_ONCE"].get(mode as usize)
            {
                row.fields["playback_mode"] = label.into();
            }
        }
        Opcode::EXTENDED_COMMAND => {
            if row.number("command") == Some(0x18) {
                let mut maps = MAPS.iter();
                row.each("maps", |entry| {
                    if let Some(name) = maps.next() {
                        entry.info("land_blocks", "map_name", *name);
                    }
                });
            }
            if row.number("command") == Some(0x33) {
                compass(row, "direction");
                compass(row, "facing");
            }
            row.label("stat", &["Strength", "Dexterity", "Intelligence"]);
            for key in [
                "lock",
                "strength_lock",
                "dexterity_lock",
                "intelligence_lock",
            ] {
                row.label(key, LOCKS);
            }
            row.label("skill", SKILLS);
            row.each("entries", |entry| {
                entry.mask("flags", masks::CONTEXT_MENU);
                entry.translate("localized_text_id", "text", "");
            });
        }
        Opcode::SEASON => {
            row.boolean("play_sound");
            row.label(
                "season",
                &["Spring", "Summer", "Fall", "Winter", "Desolation"],
            );
        }
        Opcode::WEATHER => match row.number("kind") {
            Some(0xFE | 0xFF) => row.add("kind", "kind_name", "Clear"),
            _ => row.label("kind", &["Rain", "FierceStorm", "Snow", "Storm"]),
        },
        Opcode::TARGET | Opcode::MULTI_PLACEMENT => {
            row.label("kind", &["Object", "Location"]);
            row.label("flags", &["Neutral", "Harmful", "Beneficial", "Cancel"]);
        }
        Opcode::WAR_MODE => row.boolean("enabled"),
        Opcode::TRADE => row.label(
            "action",
            &["Open", "Cancel", "Accept", "UpdateGold", "UpdateLedger"],
        ),
        Opcode::EFFECT | Opcode::HUED_EFFECT | Opcode::PARTICLE_EFFECT => effect(row),
        Opcode::BUFF => {
            buff_icon(row);
            row.each("effects", |effect| {
                buff_icon(effect);
                for field in ["title", "description", "extra"] {
                    effect.translate(
                        field,
                        &format!("{field}_text"),
                        &format!("{field}_arguments"),
                    );
                }
            });
        }
        Opcode::BOAT_MOVEMENT => {
            compass(row, "direction");
            compass(row, "facing");
        }
        _ => {}
    }
}
