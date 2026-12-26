//! Mask names follow ServUO ExpansionInfo and the corresponding packet writers.
//! Preserve the full value, including any shard-specific bits.
use serde::Serializer;

pub(in crate::plugins::uo) type Bits = &'static [(u64, &'static str)];

pub(in crate::plugins::uo) const CLIENT: Bits = &[
    (1, "FELUCCA"),
    (2, "TRAMMEL"),
    (4, "ILSHENAR"),
    (8, "MALAS"),
    (0x10, "TOKUNO"),
    (0x20, "TER_MUR"),
    (0x100, "UOTD"),
];

const FEATURES: Bits = &[
    (1, "T2A"),
    (2, "UOR"),
    (4, "UOTD"),
    (8, "LBR"),
    (0x10, "AOS"),
    (0x20, "SIXTH_CHARACTER_SLOT"),
    (0x40, "SE"),
    (0x80, "ML"),
    (0x100, "EIGHTH_AGE"),
    (0x200, "NINTH_AGE"),
    (0x400, "TENTH_AGE"),
    (0x800, "INCREASED_STORAGE"),
    (0x1000, "SEVENTH_CHARACTER_SLOT"),
    (0x2000, "ROLEPLAY_FACES"),
    (0x4000, "TRIAL_ACCOUNT"),
    (0x8000, "LIVE_ACCOUNT"),
    (0x10000, "SA"),
    (0x20000, "HS"),
    (0x40000, "GOTHIC"),
    (0x80000, "RUSTIC"),
    (0x100000, "JUNGLE"),
    (0x200000, "SHADOWGUARD"),
    (0x400000, "TOL"),
    (0x800000, "EJ"),
];

pub(super) const CHARACTER_LIST: Bits = &[
    (2, "OVERWRITE_CONFIG_BUTTON"),
    (4, "ONE_CHARACTER_SLOT"),
    (8, "CONTEXT_MENUS"),
    (0x10, "SLOT_LIMIT"),
    (0x20, "AOS"),
    (0x40, "SIXTH_CHARACTER_SLOT"),
    (0x80, "SE"),
    (0x100, "ML"),
    (0x600, "KR"),
    (0x400, "UO3D_CLIENT"),
    (0x1000, "SEVENTH_CHARACTER_SLOT"),
    (0x4000, "NEW_MOVEMENT_SYSTEM"),
    (0x8000, "NEW_FELUCCA_AREAS"),
];

pub(super) const CONTEXT_MENU: Bits = &[
    (1, "DISABLED"),
    (2, "ARROW"),
    (4, "HIGHLIGHTED"),
    (0x20, "COLORED"),
];

pub(in crate::plugins::uo) const TILE: Bits = &[
    (0x00000001, "BACKGROUND"),
    (0x00000002, "WEAPON"),
    (0x00000004, "TRANSPARENT"),
    (0x00000008, "TRANSLUCENT"),
    (0x00000010, "WALL"),
    (0x00000020, "DAMAGING"),
    (0x00000040, "IMPASSABLE"),
    (0x00000080, "WET"),
    (0x00000200, "SURFACE"),
    (0x00000400, "BRIDGE"),
    (0x00000800, "GENERIC"),
    (0x00001000, "WINDOW"),
    (0x00002000, "NO_SHOOT"),
    (0x00004000, "ARTICLE_A"),
    (0x00008000, "ARTICLE_AN"),
    (0x00010000, "INTERNAL"),
    (0x00020000, "FOLIAGE"),
    (0x00040000, "PARTIAL_HUE"),
    (0x00100000, "MAP"),
    (0x00200000, "CONTAINER"),
    (0x00400000, "WEARABLE"),
    (0x00800000, "LIGHT_SOURCE"),
    (0x01000000, "ANIMATION"),
    (0x02000000, "HOVER_OVER"),
    (0x08000000, "ARMOR"),
    (0x10000000, "ROOF"),
    (0x20000000, "DOOR"),
    (0x40000000, "STAIR_BACK"),
    (0x80000000, "STAIR_RIGHT"),
];

pub(in crate::plugins::uo) const ASSISTANT: Bits = &[
    (1 << 0, "FILTER_WEATHER"),
    (1 << 1, "FILTER_LIGHT"),
    (1 << 2, "SMART_TARGET"),
    (1 << 3, "RANGED_TARGET"),
    (1 << 4, "AUTO_OPEN_DOORS"),
    (1 << 5, "DEQUIP_ON_CAST"),
    (1 << 6, "AUTO_POTION_EQUIP"),
    (1 << 7, "POISONED_CHECKS"),
    (1 << 8, "LOOPED_MACROS"),
    (1 << 9, "USE_ONCE_AGENT"),
    (1 << 10, "RESTOCK_AGENT"),
    (1 << 11, "SELL_AGENT"),
    (1 << 12, "BUY_AGENT"),
    (1 << 13, "POTION_HOTKEYS"),
    (1 << 14, "RANDOM_TARGETS"),
    (1 << 15, "CLOSEST_TARGETS"),
    (1 << 16, "OVERHEAD_HEALTH"),
    (1 << 17, "AUTOLOOT_AGENT"),
    (1 << 18, "BONE_CUTTER_AGENT"),
    (1 << 19, "JSCRIPT_MACROS"),
    (1 << 20, "AUTO_REMOUNT"),
];

pub(in crate::plugins::uo) const MAHJONG_OPTIONS: Bits =
    &[(1, "SHOW_SCORES"), (2, "SPECTATOR_VISION")];

pub(in crate::plugins::uo) fn format(value: u64, bytes: usize, bits: &[(u64, &str)]) -> String {
    use std::fmt::Write;
    let width = bytes * 2;
    let mut result = format!("0x{value:0width$X}: ");
    if value == 0 {
        result.push_str("NONE");
        return result;
    }
    let mut rest = value;
    let mut separator = "";
    for &(mask, name) in bits {
        if rest & mask == mask {
            result.push_str(separator);
            result.push_str(name);
            separator = " | ";
            rest &= !mask;
        }
    }
    if rest != 0 {
        let _ = write!(result, "{separator}UNKNOWN_0x{rest:X}");
    }
    result
}

pub(in crate::plugins::uo) fn client<S: Serializer>(
    value: &u32,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format((*value).into(), 4, CLIENT))
}

pub(in crate::plugins::uo) fn features<S: Serializer, T: Copy + Into<u32>>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format(
        u64::from((*value).into()),
        size_of::<T>(),
        FEATURES,
    ))
}
