use super::{Activity, Value, event, label, named, spell_label};

fn item(row: &Value) -> Option<String> {
    row["item_entry"].as_u64().filter(|&id| id != 0)?;
    let item = named(row, "item_entry", "item_name")?;
    Some(if item.starts_with('#') {
        format!("Item {item}")
    } else {
        item
    })
}

pub(super) fn creation(row: &Value) -> Option<Activity> {
    // The same opcode reports loot, purchases and quest rewards.
    if row["created"] != 1 {
        return None;
    }
    let player = row["player_guid"].as_u64()?;
    let count = row["count"].as_u64()?;
    Some(event(
        "CRAFT",
        "item_entry",
        format!("{} · {} ×{count}", label(row, player), item(row)?),
        &[player],
    ))
}

pub(super) fn enchant(row: &Value) -> Option<Activity> {
    let caster = row["caster_guid"].as_u64()?;
    let target = row["target_guid"].as_u64()?;
    let enchant = named(row, "enchantment_id", "enchantment_name")?;
    let participants = if caster == 0 {
        format!("{} (owner)", label(row, target))
    } else if caster == target || target == 0 {
        label(row, caster)
    } else {
        format!("{} → {}", label(row, caster), label(row, target))
    };
    Some(event(
        "ENCHANT",
        "enchantment_id",
        format!("{enchant} · {participants} · {}", item(row)?),
        &[caster, target],
    ))
}

pub(super) fn execute(row: &Value, events: &mut Vec<Activity>) -> Option<()> {
    let caster = row["caster_guid"].as_u64()?;
    let spell = spell_label(row)?;
    for (i, effect) in row["effects"].as_array()?.iter().enumerate() {
        let id = effect["effect_id"].as_u64()?;
        for (j, target) in effect["targets"].as_array()?.iter().enumerate() {
            let (kind, path, text, other) = match id {
                // This reports the spell effect. Inventory delivery and quantity
                // are confirmed separately by SMSG_ITEM_PUSH_RESULT.
                24 | 59 | 157 => ("CREATE_ITEM", "item_entry", item(target)?, 0),
                101 => ("FEED_PET", "item_entry", item(target)?, 0),
                28 | 33 | 56 | 68 | 102 | 113 => {
                    let other = target["target_guid"].as_u64()?;
                    let kind = match id {
                        28 | 56 => "SUMMON",
                        33 => "OPEN_LOCK",
                        68 => "INTERRUPT",
                        102 => "DISMISS_PET",
                        _ => "RESURRECT",
                    };
                    let mut text = label(row, other);
                    if let Some(interrupted) =
                        named(target, "interrupted_spell_id", "interrupted_spell_name")
                    {
                        text.push_str(&format!(" · {interrupted}"));
                    }
                    (kind, "target_guid", text, other)
                }
                _ => continue,
            };
            events.push(event(
                kind,
                &format!("effects/{i}/targets/{j}/{path}"),
                format!("{spell} · {} → {text}", label(row, caster)),
                &[caster, other],
            ));
        }
    }
    Some(())
}

// Build 12340 Spell.dbc IDs, applied only to item-sourced casts. Categories
// 11 and 59 cover most food and drinks. Category 4 also includes non-potions
// such as runes and injectors, so only recognized potion effects are listed.
#[rustfmt::skip]
pub(super) fn use_kind(spell: u64) -> &'static str {
    match spell {
        433..=435 | 1127 | 1129 | 1131 | 2639 | 5004..=5007 | 6410 | 7737 | 9177 | 10256 | 10257
        | 15852 | 18071 | 18124 | 18229..=18234 | 21149 | 22731 | 23540..=23542 | 23692 | 24005
        | 24384 | 24409..=24411 | 24707 | 24800 | 24869 | 25660 | 25690 | 25692 | 25693 | 25695
        | 25697 | 25700 | 25702 | 25886 | 25888 | 25990 | 26030 | 26260 | 26263 | 26401 | 26472
        | 26474 | 27094 | 28616 | 29008 | 29055 | 29073 | 32112 | 33253 | 33255 | 33258 | 33260
        | 33262 | 33264 | 33266 | 33269 | 33725 | 33772 | 33773 | 35270 | 35271 | 40543 | 40745
        | 40768 | 41030 | 42308 | 42309 | 42311 | 42760 | 42919 | 42965 | 43180 | 43763 | 43777
        | 45548 | 45618 | 46683 | 46812 | 46898 | 48720 | 53283 | 57069 | 57084 | 57649 | 58886
        | 61829 | 61874 | 64056 | 64345 | 64355 | 65418..=65422 | 66478 | 71068 | 71071 | 71073
        | 71074 => "EAT",
        430..=432 | 1133 | 1135 | 1137 | 10250 | 11007..=11009 | 11629 | 18140 | 22734 | 23698
        | 24355 | 24427 | 25691 | 25696 | 26261 | 26389 | 26402 | 26473 | 26475 | 27089 | 29007
        | 29029 | 29041 | 29220 | 30024 | 34291 | 39980 | 40651 | 42255..=42264 | 42523 | 43154
        | 43155 | 43182 | 43183 | 43706 | 43864 | 43957 | 43959..=43961 | 44107 | 44109..=44116
        | 44540 | 45019 | 45020 | 46755 | 46876 | 46927 | 47371 | 49494 | 50369 | 50986 | 52911
        | 53373 | 55296 | 57073 | 61830 | 64356 | 65363 | 66041 | 69560 | 69561 | 72623 => "DRINK",
        436 | 438..=441 | 2023 | 2024 | 2370 | 2597 | 2599 | 2600 | 4042 | 6612 | 6613 | 6615
        | 11387 | 11903 | 17528 | 17530 | 17531 | 17534 | 21393..=21396 | 22729 | 24364 | 28495
        | 28499 | 28504 | 28508 | 28548 | 38908 | 38929 | 41617..=41620 | 43185 | 43186 | 49748
        | 53144 | 53670 | 53750 | 53908 | 53909 | 54572 | 58862 | 58864 | 61371 => "POTION",
        _ => "ITEM_USE",
    }
}
