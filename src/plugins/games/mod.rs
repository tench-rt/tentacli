//! Game protocols and their packet processors.

#[cfg(any(
    feature = "barony",
    feature = "cs16",
    feature = "mindustry",
    feature = "necesse",
    feature = "oa",
    feature = "terraria",
    feature = "tes3mp",
    feature = "uo",
    feature = "windward"
))]
mod opcodes;

#[cfg(feature = "barony")]
pub mod barony;
#[cfg(feature = "cs16")]
pub mod cs16;
#[cfg(feature = "mindustry")]
pub mod mindustry;
#[cfg(feature = "necesse")]
pub mod necesse;
#[cfg(feature = "oa")]
pub mod openarena;
#[cfg(feature = "terraria")]
pub mod terraria;
#[cfg(feature = "tes3mp")]
pub mod tes3mp;
#[cfg(feature = "uo")]
pub mod uo;
#[cfg(feature = "windward")]
pub mod windward;
pub mod wow;

/// Pick a real top-level field for an event without a dedicated projection.
/// Derived labels, nested batches and opaque bodies have no implicit range.
#[cfg(any(feature = "wow-wotlk", feature = "uo"))]
fn event_field<'a>(packet: &crate::client::Packet, row: &'a serde_json::Value) -> &'a str {
    let Some(fields) = row.as_object() else {
        return "";
    };
    fields
        .iter()
        .filter(|(key, value)| {
            !value.is_object()
                && !value.is_array()
                && !value.is_null()
                && packet.field_bits(key).is_some()
        })
        .min_by_key(|(key, _)| {
            !matches!(
                key.as_str(),
                "spell_id"
                    | "item_entry"
                    | "quest_id"
                    | "target_guid"
                    | "serial"
                    | "item"
                    | "target"
                    | "command"
                    | "zone_id"
            )
        })
        .map_or("", |(key, _)| key)
}
