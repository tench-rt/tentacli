//! Vanilla subclass fields are inline. A new class or mission can shift
//! all following fields, so only continue past known movement layouts.
use super::super::{
    decode::Decoder,
    inventory::types::{inventory, stack},
    player, social,
};
use anyhow::Result;

pub(super) fn human(name: &str) -> bool {
    matches!(
        name,
        "elderhuman"
            | "hunterhuman"
            | "minerhuman"
            | "explorerhuman"
            | "friendlywitchhuman"
            | "alchemisthuman"
            | "anglerhuman"
            | "blacksmithhuman"
            | "farmerhuman"
            | "gunsmithhuman"
            | "magehuman"
            | "friendlyjonashuman"
            | "pawnbrokerhuman"
            | "animalkeeperhuman"
            | "stylisthuman"
            | "piratehuman"
            | "traderhuman"
            | "exoticmerchanthuman"
    )
}

fn farm(name: &str) -> bool {
    matches!(
        name,
        "cow" | "bull" | "pig" | "boar" | "sheep" | "ram" | "chicken" | "rooster"
    )
}

pub(super) fn motion(d: &mut Decoder<'_>, name: &str) -> Result<bool> {
    match name {
        "bird" | "cardinalbird" | "canarybird" | "bluebird" => {
            // CritterMob adds isRunning before BirdMob writes its height.
            // At spawn this usually falls on bit 5, ahead of the mana bit.
            d.flag("running")?;
            d.f32("flight_height")?;
        }
        "firefly" | "butterfly" => {
            d.flag("running")?;
            d.f32("flight_height_delta")?;
            d.i16("flight_seed")?;
        }
        "minecart" => {
            d.f32("rail_speed")?;
            d.bits("rail_direction", 2)?;
        }
        name if farm(name) => {
            // FriendlyRopableMob sends a holder UID and a nullable inline
            // rope stack. Only an attached rope has a range in pixels.
            d.i32("rope_holder_uid")?;
            let mut attached = false;
            d.group("rope", |d| {
                attached = super::super::inventory::types::optional_stack(d)?;
                Ok(())
            })?;
            if attached {
                d.u16("rope_range")?;
            }
            d.f32("hunger")?;
            if d.flag("breeding")? {
                d.i64("next_birth_ms")?;
            }
            match name {
                "cow" => {
                    d.i64("next_milk_ms")?;
                }
                "sheep" | "ram" => {
                    d.i64("next_shear_ms")?;
                }
                "chicken" => {
                    d.i64("next_egg_ms")?;
                    d.flag("fertilized")?;
                }
                _ => {}
            }
        }
        name if human(name) => {
            if d.flag("using_object")? {
                d.i32("tile_x")?;
                d.i32("tile_y")?;
            }
            if d.flag("on_mission")? {
                d.u16("mission_id")?;
                return Ok(false);
            }
            d.i32("quality_of_life")?;
            d.i32("happiness")?;
            d.f32("recreation")?;
            d.f32("hunger")?;
            d.flag("on_strike")?;
            d.flag("mission_complete")?;
            d.flag("mission_failed")?;
            if d.flag("downed")? {
                d.bits("downed_state", 2)?;
            }
            if matches!(
                name,
                "hunterhuman" | "minerhuman" | "explorerhuman" | "friendlywitchhuman"
            ) {
                d.flag("lost")?;
            }
        }
        "duck" | "mouse" | "spider" | "rabbit" | "squirrel" | "snowhare" | "stealthbaskethuman"
        | "crab" | "frog" | "scorpion" | "swampslug" | "turtle" => {
            d.flag("running")?;
        }
        "zombie"
        | "zombiearcher"
        | "goblin"
        | "vampire"
        | "giantcavespider"
        | "trenchcoatgoblinstacked" => {}
        name if name.ends_with("caveling") => {}
        _ => return Ok(false),
    }
    Ok(true)
}

// HumanMob registers these in constructor order. AdventurePartyHumanHandler
// adds its player slot between the command and equipment flags. HumanShop
// appends the authentication of the player being followed on a quest.
pub(super) fn fields(d: &mut Decoder<'_>) -> Result<()> {
    for index in 0..8 {
        field(d, index)?;
    }
    Ok(())
}

pub(super) fn field(d: &mut Decoder<'_>, index: u16) -> Result<()> {
    match index {
        0 => {
            d.flag("has_orders")?;
        }
        1 => {
            d.i32("party_slot")?;
        }
        2 => {
            d.flag("manage_equipment")?;
        }
        3 => {
            d.flag("strike_field")?;
        }
        4 => {
            d.flag("hide_low_health")?;
        }
        5 => {
            d.i32("team")?;
        }
        6 => d.private_id("owner_redacted")?,
        7 => d.private_id("quest_player_redacted")?,
        _ => anyhow::bail!("Unknown HumanShop field {index}"),
    }
    Ok(())
}

pub(super) fn work(d: &mut Decoder<'_>) -> Result<()> {
    if d.flag("has_home")? {
        d.i32("home_tile_x")?;
        d.i32("home_tile_y")?;
    }
    d.f32("hunger")?;
    if d.flag("ate_food")? {
        d.registry("food", super::super::catalog::ITEM)?;
    }
    let n = d.u16("inventory_size")?;
    d.list("inventory", n.into(), |d, _| {
        super::super::inventory::types::stack(d)
    })?;
    Ok(())
}

fn settler(d: &mut Decoder<'_>) -> Result<()> {
    if d.flag("settled")? {
        d.i32("settlement_uid")?;
    }
    d.i32("visitor_settlement_uid")?;
    d.i32("settler_seed")?;
    let count = d.u16("traits_count")?;
    d.list("traits", count.into(), |d, _| {
        // Only FavoriteDishSettlerPersonality has a payload in 1.4.1.
        if d.u16("trait_id")? == 21 {
            d.i32("favorite_food_id")?;
        }
        Ok(())
    })?;
    if d.flag("romance")? {
        d.i32("romance_type")?;
        if d.flag("player_relationship")? {
            d.private_id("partner_redacted")?;
            if d.flag("player_name_known")? {
                d.string("partner_name")?;
            }
        }
        if d.flag("settler_relationship")? {
            d.i32("partner_uid")?;
            if d.flag("settler_name_known")? {
                d.string("partner_name")?;
            }
        }
    }
    if d.flag("custom_look")? {
        d.group("look", player::types::look)?;
    }
    if d.flag("named")? {
        d.string("name")?;
    }
    d.group("work", work)?;
    if d.flag("busy")? {
        d.group("activity", social::types::message)?;
    }
    d.group("gear", inventory)
}

pub(super) fn spawn(d: &mut Decoder<'_>, name: &str) -> Result<()> {
    match name {
        "giantcavespider" => {
            d.u16("variant_id")?;
        }
        "firefly" => {
            d.bits("variant_id", 2)?;
        }
        "butterfly" => {
            d.bits("variant_id", 4)?;
        }
        name if name.ends_with("caveling") => d.group("carried", stack)?,
        name if human(name) => settler(d)?,
        name if farm(name) => {
            if d.flag("for_sale")? {
                let n = d.u16("cost_count")?;
                d.list("costs", n.into(), |d, _| {
                    stack(d)?;
                    d.flag("match_attributes")?;
                    Ok(())
                })?;
            }
            d.f32("tameness")?;
            d.i64("grow_up_ms")?;
        }
        _ => {}
    }
    Ok(())
}
