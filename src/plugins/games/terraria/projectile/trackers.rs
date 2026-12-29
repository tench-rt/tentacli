use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // TrackedProjectileReference.Write serializes a packed key and type
    // for the player's portable piggy bank and void vault in that order.
    player_slot: u8,
    bank_key: u32,
    bank_type: i16,
    vault_key: u32,
    vault_type: i16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            for (key, ty) in [
                (incoming.bank_key, incoming.bank_type),
                (incoming.vault_key, incoming.vault_type),
            ] {
                if ty > 0 {
                    world.participant(Key::Projectile(key), row);
                }
            }
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
