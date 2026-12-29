//! Numeric identities for the vanilla PC 329 protocol. Names are indexed by
//! Terraria.ID constants, with en-US ItemName, NPCName and ProjectileName
//! labels where available. Unlocalized types use their actual ID symbol.
//! No client installation is needed when inspecting a capture.

mod buff;
mod item;
mod npc;
mod projectile;
mod tile;
mod wall;

fn label(names: &[&str], id: i32, first: i32, kind: &str) -> String {
    usize::try_from(id - first)
        .ok()
        .and_then(|i| names.get(i))
        .filter(|s| !s.is_empty())
        .map(|s| (*s).to_owned())
        .unwrap_or_else(|| format!("{kind} type {id}"))
}

pub(super) fn npc(id: i16) -> String {
    label(npc::NAMES, i32::from(id), -65, "NPC")
}

pub(super) fn item(id: i16) -> String {
    label(item::NAMES, i32::from(id), -24, "Item")
}

pub(super) fn projectile(id: i16) -> String {
    label(projectile::NAMES, i32::from(id), 0, "Projectile")
}

pub(super) fn tile(id: u16) -> String {
    label(tile::NAMES, i32::from(id), 0, "Tile")
}

pub(super) fn wall(id: u16) -> String {
    label(wall::NAMES, i32::from(id), 0, "Wall")
}

pub(super) fn buff(id: u16) -> String {
    label(buff::NAMES, i32::from(id), 0, "Buff")
}
