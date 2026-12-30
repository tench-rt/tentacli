use super::super::decode::Decoder;
use anyhow::Result;

// PlayerStats registers its scalar counters before the lists. The full
// form omits IDs. A delta prefixes each changed field with its index.
const COUNTERS: &[&str] = &[
    "time_played",
    "distance_ran",
    "distance_ridden",
    "damage_dealt",
    "damage_taken",
    "deaths",
    "island_travels",
    "objects_mined",
    "objects_placed",
    "tiles_mined",
    "tiles_placed",
    "fish_caught",
    "quests_completed",
    "money_earned",
    "items_sold",
    "money_spent",
    "items_bought",
    "items_enchanted",
    "items_upgraded",
    "items_salvaged",
    "ladders_used",
    "doors_used",
    "plates_triggered",
    "levers_flicked",
    "homestones_used",
    "waystones_used",
    "crafted_items",
    "crates_broken",
];
const LISTS: &[(&str, bool)] = &[
    ("type_damage_dealt", true),
    ("set_bonuses_worn", false),
    ("trinkets_worn", false),
    ("biomes_known", false),
    ("discovered_journal_entries", false),
    ("items_obtained", false),
    ("mob_kills", true),
    ("food_consumed", true),
    ("potions_consumed", true),
];

const CHALLENGES: &[&str] = &["challenges_completed", "challenges_claimed"];
const INCURSIONS: &[&str] = &["opened_incursions", "completed_incursions"];
const FIELDS: usize = COUNTERS.len() + LISTS.len() + INCURSIONS.len() + CHALLENGES.len() + 1;

fn table(d: &mut Decoder<'_>, (field, amount): (&str, bool), delta: bool) -> Result<()> {
    let n = d.u16(&format!("{field}_count"))?;
    d.list(field, n.into(), |d, _| {
        d.u16("id")?;
        if amount {
            d.i32("amount")?;
        }
        // BiomesVisitedStat and JournalEntriesDiscovered can revoke an
        // entry. Only these two dirty lists have a bit after each ID.
        if delta && matches!(field, "biomes_known" | "discovered_journal_entries") {
            d.flag("present")?;
        }
        Ok(())
    })
}

fn incursions(d: &mut Decoder<'_>) -> Result<()> {
    // IncursionBiomeStats groups mission counts by biome, data type and tier.
    d.i32("total")?;
    let n = d.u16("biome_count")?;
    d.list("biomes", n.into(), |d, _| {
        d.u16("incursion_biome_id")?;
        d.i32("total")?;
        let n = d.u16("mission_count")?;
        d.list("missions", n.into(), |d, _| {
            d.u16("mission_id")?;
            d.i32("total")?;
            let n = d.u16("tier_count")?;
            d.list("tiers", n.into(), |d, _| {
                d.u16("tier")?;
                d.i32("amount")?;
                Ok(())
            })
        })
    })
}

fn stat(d: &mut Decoder<'_>, index: usize, delta: bool) -> Result<()> {
    if let Some(key) = COUNTERS.get(index) {
        d.i32(key)?;
        return Ok(());
    }
    let index = index - COUNTERS.len();
    if let Some(&list) = LISTS.get(index) {
        return table(d, list, delta);
    }
    let index = index - LISTS.len();
    if let Some(key) = INCURSIONS.get(index) {
        return d.group(key, incursions);
    }
    let index = index - INCURSIONS.len();
    if let Some(&key) = CHALLENGES.get(index) {
        return table(d, (key, false), delta);
    }
    // GNDItemMapStat keeps explicit clears separate from ordinary updates.
    d.group("challenges_data", |d| {
        if delta {
            super::super::gnd::delta(d)?;
        } else {
            super::super::gnd::map(d)?;
        }
        let n = d.u16("removed_count")?;
        d.values("removed", n.into(), |d, k| d.i32(k).map(|_| ()))
    })
}

pub(super) fn full(d: &mut Decoder<'_>) -> Result<()> {
    for i in 0..FIELDS {
        stat(d, i, false)?;
    }
    Ok(())
}

pub(super) fn changed(d: &mut Decoder<'_>) -> Result<()> {
    // EmptyStats.setupDirtyPacket ends a sparse update with Short.MAX_VALUE.
    for index in 0..=FIELDS {
        let field = d.u16(&format!("field_{index}"))? as usize;
        if field == i16::MAX as usize {
            return Ok(());
        }
        anyhow::ensure!(field < FIELDS, "Unregistered Necesse statistic {field}");
        stat(d, field, true)?;
    }
    anyhow::bail!("Missing Necesse statistics terminator")
}
