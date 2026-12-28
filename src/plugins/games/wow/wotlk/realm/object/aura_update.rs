use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::aura_update_all::AuraFlags;
use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::object::types::packed_guid::PackedGuid;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    guid: PackedGuid,
    aura_slot: u8,
    // Build 12340 ends the record here when clearing a slot.
    spell_id: u32,
    #[br(if(spell_id != 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    aura_flags: Option<AuraFlags>,
    #[br(if(spell_id != 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    aura_level: Option<u8>,
    // Stack count for stackable spells, remaining proc charges otherwise.
    #[br(if(spell_id != 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    stacks_or_charges: Option<u8>,
    #[br(if(aura_flags.is_some_and(|f| !f.contains(AuraFlags::NOT_CASTER))))]
    #[serde(skip_serializing_if = "Option::is_none")]
    caster_guid: Option<PackedGuid>,
    // Both durations are in milliseconds.
    #[br(if(aura_flags.is_some_and(|f| f.contains(AuraFlags::DURATION))))]
    #[serde(skip_serializing_if = "Option::is_none")]
    aura_max_duration: Option<u32>,
    #[br(if(aura_flags.is_some_and(|f| f.contains(AuraFlags::DURATION))))]
    #[serde(skip_serializing_if = "Option::is_none")]
    aura_duration: Option<u32>,
}

pub struct Handler;
#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let _ = Incoming::unpack(packet)?;
        Ok(vec![])
    }
}
