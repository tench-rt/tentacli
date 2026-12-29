//! OpenArena 0.8.8 bg_itemlist. ET_ITEM.modelindex and pickup events use
//! the same one-based item numbers. Zero is reserved for an empty slot.

use Pickup::*;

enum Pickup {
    Armor(i32),
    Health(i32),
    Weapon(i32, &'static str),
    Unlimited(&'static str),
    Ammo(i32, &'static str),
    Powerup(i32, &'static str),
    Holdable(&'static str),
    Persistent(&'static str),
    Team(&'static str),
}

struct Item {
    name: &'static str,
    class: &'static str,
    pickup: Pickup,
}

const fn item(name: &'static str, class: &'static str, pickup: Pickup) -> Item {
    Item {
        name,
        class,
        pickup,
    }
}

// Keep the wire order, including the expansion items after the two CTF flags.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    item("Armor Shard", "item_armor_shard", Armor(5)),
    item("Armor", "item_armor_combat", Armor(50)),
    item("Heavy Armor", "item_armor_body", Armor(100)),

    item("5 Health", "item_health_small", Health(5)),
    item("25 Health", "item_health", Health(25)),
    item("50 Health", "item_health_large", Health(50)),
    item("Mega Health", "item_health_mega", Health(100)),

    item("Gauntlet", "weapon_gauntlet", Unlimited("Hits at melee range. Uses no ammo.")),
    item("Shotgun", "weapon_shotgun", Weapon(10, "Fires 11 pellets per shot.")),
    item("Machine Gun", "weapon_machinegun", Weapon(40, "Fires rapid hitscan bullets.")),
    item("Grenade Launcher", "weapon_grenadelauncher", Weapon(10, "Fires bouncing grenades.")),
    item("Rocket Launcher", "weapon_rocketlauncher", Weapon(10, "Rockets deal splash damage.")),
    item("Lightning Gun", "weapon_lightning", Weapon(100, "Continuous 768-unit beam.")),
    item("Railgun", "weapon_railgun", Weapon(10, "Pierces up to 4 targets.")),
    item("Plasma Gun", "weapon_plasmagun", Weapon(50, "Fires rapid plasma bolts.")),
    item("BFG", "weapon_bfg", Weapon(20, "Fires explosive energy orbs.")),
    item("Grappling Hook", "weapon_grapplinghook", Unlimited("Pulls you to an anchor. Unlimited ammo.")),

    item("Shells", "ammo_shells", Ammo(10, "Shotgun")),
    item("Bullets", "ammo_bullets", Ammo(50, "Machine Gun")),
    item("Grenades", "ammo_grenades", Ammo(5, "Grenade Launcher")),
    item("Cells", "ammo_cells", Ammo(30, "Plasma Gun")),
    item("Lightning", "ammo_lightning", Ammo(60, "Lightning Gun")),
    item("Rockets", "ammo_rockets", Ammo(5, "Rocket Launcher")),
    item("Slugs", "ammo_slugs", Ammo(10, "Railgun")),
    item("BFG Ammo", "ammo_bfg", Ammo(15, "BFG")),

    item("Personal Teleporter", "holdable_teleporter", Holdable("Teleports you to a spawn point.")),
    item("Medkit", "holdable_medkit", Holdable("Sets HP to max health plus 25.")),

    item("Quad Damage", "item_quad", Powerup(30, "Boosts weapon damage")),
    item("Battle Suit", "item_enviro", Powerup(30, "Blocks splash and fall damage")),
    item("Speed", "item_haste", Powerup(30, "Boosts speed and fire rate")),
    item("Invisibility", "item_invis", Powerup(30, "Cloaks the player")),
    item("Regeneration", "item_regen", Powerup(30, "Regenerates health")),
    item("Flight", "item_flight", Powerup(60, "Grants free flight")),

    item("Red Flag", "team_CTF_redflag", Team("Red defends this flag. Blue can steal it.")),
    item("Blue Flag", "team_CTF_blueflag", Team("Blue defends this flag. Red can steal it.")),

    item("Kamikaze", "holdable_kamikaze", Holdable("Detonates a blast around the user.")),
    item("Portal", "holdable_portal", Holdable("Places a portal exit, then an entrance.")),
    item("Invulnerability", "holdable_invulnerability", Holdable("Grants 10 s of invulnerability.")),

    item("Nails", "ammo_nails", Ammo(20, "Nailgun")),
    item("Proximity Mines", "ammo_mines", Ammo(10, "Proximity Launcher")),
    item("Chaingun Belt", "ammo_belt", Ammo(100, "Chaingun")),

    item("Scout", "item_scout", Persistent("Boosts speed by 50%. Disables armor.")),
    item("Guard", "item_guard", Persistent("Doubles max HP. Fills HP and armor.")),
    item("Doubler", "item_doubler", Persistent("Doubles weapon damage while carried.")),
    item("Ammo Regeneration", "item_ammoregen", Persistent("Restores ammo for weapons you own.")),

    item("Neutral Flag", "team_CTF_neutralflag", Team("Carry it to the enemy base to score.")),
    item("Red Cube", "item_redcube", Team("Blue collects this skull. Red destroys it.")),
    item("Blue Cube", "item_bluecube", Team("Red collects this skull. Blue destroys it.")),

    item("Nailgun", "weapon_nailgun", Weapon(10, "Fires 15 nails per burst.")),
    item("Proximity Launcher", "weapon_prox_launcher", Weapon(5, "Plants sticky mines.")),
    item("Chaingun", "weapon_chaingun", Weapon(80, "Rapid fire with wide spread.")),

    item("Point A (Blue)", "team_DD_pointAblue", Team("Blue holds A. Hold both for 10 s to score.")),
    item("Point B (Blue)", "team_DD_pointBblue", Team("Blue holds B. Hold both for 10 s to score.")),
    item("Point A (Red)", "team_DD_pointAred", Team("Red holds A. Hold both for 10 s to score.")),
    item("Point B (Red)", "team_DD_pointBred", Team("Red holds B. Hold both for 10 s to score.")),
    item("Point A (White)", "team_DD_pointAwhite", Team("A is neutral. Hold both for 10 s to score.")),
    item("Point B (White)", "team_DD_pointBwhite", Team("B is neutral. Hold both for 10 s to score.")),

    item("Neutral Domination Point", "team_dom_pointWhite", Team("Touch to claim this neutral control point.")),
    item("Red Domination Point", "team_dom_pointRed", Team("Scores for Red until Blue captures it.")),
    item("Blue Domination Point", "team_dom_pointBlue", Team("Scores for Blue until Red captures it.")),
];

pub fn name(index: usize) -> String {
    if index == 0 {
        return "Item".into();
    }
    ITEMS
        .get(index - 1)
        .map_or_else(|| format!("Item #{index}"), |item| item.name.into())
}

// Only these four pickup routines read the BSP count. Armor always uses
// bg_itemlist.quantity. Holdables do not use it as an effect duration.
pub fn count_index(class: &str) -> Option<usize> {
    let index = ITEMS.iter().position(|item| item.class == class)?;
    matches!(
        ITEMS[index].pickup,
        Health(_) | Weapon(..) | Ammo(..) | Powerup(..)
    )
    .then_some(index + 1)
}

pub fn details(index: usize, count: Option<i32>, dropped: bool) -> Option<(&'static str, String)> {
    let item = ITEMS.get(index.checked_sub(1)?)?;
    Some(match item.pickup {
        Armor(amount) => ("ARMOR", format!("Adds up to {amount} armor points.")),
        Health(base) => {
            // Pickup_Health chooses the cap from the stock size, even if count was changed.
            let amount = count.unwrap_or(base);
            let text = if amount < 0 {
                format!("Removes {} HP.", amount.unsigned_abs())
            } else if matches!(base, 5 | 100) {
                format!("Adds {amount} HP. Can exceed max health.")
            } else {
                format!("Restores {amount} HP up to max health.")
            };
            ("HEALTH", text)
        }
        Weapon(base, effect) => {
            // Pickup_Weapon can top up an existing reserve or add a single shot.
            // A negative map count gives the weapon without any ammunition.
            let ammo = count.unwrap_or(base).max(0);
            ("WEAPON", format!("{effect} Base ammo {ammo}."))
        }
        Unlimited(effect) => ("WEAPON", effect.into()),
        Ammo(base, weapon) => {
            let amount = count.unwrap_or(base);
            let action = if amount < 0 { "Reduces" } else { "Refills" };
            (
                "AMMO",
                format!("{action} {weapon} ammo by {}.", amount.unsigned_abs()),
            )
        }
        Powerup(base, effect) => {
            // TossClientItems sets a server-side count from the remaining time.
            let text = if dropped {
                format!("{effect}. Time left unknown.")
            } else if let Some(seconds) = count.filter(|n| *n < 0) {
                format!(
                    "Reduces {} time by {} s.",
                    item.name,
                    seconds.unsigned_abs()
                )
            } else {
                let seconds = count.unwrap_or(base);
                format!("{effect} for {seconds} s.")
            };
            ("POWERUP", text)
        }
        Holdable(effect) => ("HOLDABLE", effect.into()),
        Persistent(effect) => ("PERSISTENT_POWERUP", effect.into()),
        Team(effect) => ("TEAM", effect.into()),
    })
}
