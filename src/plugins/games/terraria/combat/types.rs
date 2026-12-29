use binrw::BinRead;
use serde::Serialize;
use serde_json::Value;

use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{Key, World};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Reason {
    // PlayerDeathReason.FromReader follows the bits in ascending order.
    // The local projectile index is not a network ProjectileKey.
    flags: u8,
    #[br(if(flags & 1 != 0))]
    player: Option<i16>,
    #[br(if(flags & 2 != 0))]
    npc: Option<i16>,
    #[br(if(flags & 4 != 0))]
    local_projectile: Option<i16>,
    #[br(if(flags & 8 != 0))]
    other: Option<u8>,
    #[br(if(flags & 16 != 0))]
    projectile_type: Option<i16>,
    #[br(if(flags & 32 != 0))]
    item_type: Option<i16>,
    #[br(if(flags & 64 != 0))]
    item_prefix: Option<u8>,
    #[br(if(flags & 128 != 0))]
    custom: Option<Text>,
}

impl Reason {
    pub fn describe(&self, world: &World, row: &mut Value) {
        if let Some(slot) = self
            .player
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| *n < 255)
        {
            world.participant(Key::Player(slot), row);
        }
        if let Some(slot) = self.npc.and_then(|n| u8::try_from(n).ok()) {
            world.participant(Key::Npc(slot), row);
        }
        if let Some(ty) = self.item_type {
            row["weapon"] = catalog::item(ty).into();
        }
        if let Some(ty) = self.projectile_type {
            row["projectile"] = catalog::projectile(ty).into();
        }
    }
}
