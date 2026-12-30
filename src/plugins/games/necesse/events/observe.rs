use super::super::{level::types::Bounds, opcodes::Opcode as Op, transport};
use super::types::{Tracker, int};
use crate::client::{SharedContext, prelude::*};
use serde_json::Value;

pub(super) struct Handler;

impl Tracker {
    fn reset(&mut self, v: &mut Value) {
        self.leave(v, |_| true);
        self.pending_attackers.clear();
        self.center = None;
        self.hash = None;
        self.level = None;
        self.awaiting_level = false;
    }

    fn set_level(&mut self, v: &mut Value) {
        if self.level.is_none() {
            // The first player reply may arrive before the first LevelData.
            // Keep the same IDs and attach the map to any early updates.
            let level = v["level"]["name"].clone();
            self.leave(v, |e| {
                e.state["level"].is_string() && e.state["level"] != level
            });
            for e in self.entries.values_mut() {
                e.state["level"] = level.clone();
            }
        } else if v["level"]["name"].as_str() != self.level.as_deref() {
            self.reset(v);
        }
        self.level = v["level"]["name"].as_str().map(str::to_owned);
        self.hash = int(&v["level"]["hash"]);
    }

    fn apply(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        let own = self.own.is_some_and(|id| v["slot"] == id);
        let target = v["level"]["name"].as_str();
        let other_level = self
            .hash
            .is_some_and(|hash| int(&v["level_hash"]).is_some_and(|h| h != hash));
        let unexpected = op == Op::LEVEL_DATA
            || own && matches!(op, Op::PLAYER_GENERAL | Op::SPAWN_PLAYER)
            || op == Op::PLAYER_PRIVATE_SYNC && self.awaiting_level;
        // Delivery is unordered. Late regions for a previous map stay in
        // Packets and must never repopulate Object Observer after a warp.
        if other_level
            || unexpected
                && self
                    .expected
                    .as_deref()
                    .is_some_and(|name| Some(name) != target)
        {
            v["outside_view"] = true.into();
            return;
        }
        match op {
            Op::CONNECT_APPROVED => {
                if self.own.is_none() {
                    self.own = int(&v["slot"]);
                    self.slots = v["slots"].as_u64().unwrap_or(0) as u8;
                }
            }
            Op::WORLD_DATA => self.world_clock(v),
            Op::DISCONNECT if own || v["slot"] == 255 => {
                self.reset(v);
                self.expected = None;
                self.own = None;
            }
            Op::PLAYER_LEVEL_CHANGE if own && self.level.as_deref() != target => {
                self.set_level(v);
                self.expected = self.level.clone();
                self.awaiting_level = true;
            }
            Op::PLAYER_LEVEL_CHANGE if own => {}
            Op::PLAYER_GENERAL if own && self.level.is_none() => {
                self.set_level(v);
                self.entities(packet, op, v);
            }
            Op::PLAYER_PRIVATE_SYNC if self.level.is_some() && self.level.as_deref() != target => {
                self.set_level(v);
                self.expected = self.level.clone();
                self.awaiting_level = true;
            }
            Op::LEVEL_DATA => {
                self.set_level(v);
                self.awaiting_level = false;
                self.regions(packet, op, v);
            }
            Op::UNLOAD_REGION | Op::UNLOAD_REGIONS | Op::REGION_DATA | Op::REGIONS_DATA => {
                self.regions(packet, op, v);
            }
            Op::DAMAGED_TILE_ENTITY..=Op::CHANGE_BIOME
            | Op::LOGIC_GATE_UPDATE
            | Op::LOGIC_GATE_OUTPUT_UPDATE
            | Op::CHANGE_WIRE..=Op::PLAY_OBJECT_DAMAGE_SOUND
            | Op::OBJECT_INTERACT
            | Op::OBJECT_ENTITY..=Op::OE_USE_UPDATE_FULL
            | Op::TRAP_TRIGGERED => {
                self.map_change(packet, op, v);
            }
            Op::SERVER_STATUS..=Op::REQUEST_PACKET
            | Op::REQUEST_SESSION..=Op::REQUEST_CLIENT_INSTALLED_DLC
            | Op::PLAYER_LATENCY
            | Op::CLIENT_INSTALLED_DLC
            | Op::NETWORK_UPDATE
            | Op::SPAWN_PLAYER_RECEIPT => {}
            _ => self.entities(packet, op, v),
        }
    }
}

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let op = u16::try_from(&packet.metadata.opcode)?;
        if packet.content.json.is_empty() {
            return Ok(Vec::new());
        }
        let mut v: Value = serde_json::from_str(&packet.content.json)?;
        let mut ctx = ctx.write().await;
        if let Some(tracker) = ctx.get_mut::<Tracker>() {
            tracker.apply(packet, op, &mut v);
            if v.get("object_id").is_some()
                || v.get("left_view").is_some()
                || matches!(
                    op,
                    Op::LEVEL_DATA | Op::REGIONS_DATA | Op::CHANGE_OBJECTS | Op::UNLOAD_REGIONS
                )
            {
                // Queue this exact state for each pin before the next packet.
                notify_observer(super::super::PLUGIN_LABEL, &ctx);
            }
        }
        let outputs = if v["outside_view"] == true {
            Vec::new()
        } else {
            if op == Op::LEVEL_DATA {
                ctx.insert(Bounds {
                    hash: int(&v["level"]["hash"]).unwrap_or(0),
                    size: [
                        int(&v["width"]).unwrap_or(0),
                        int(&v["height"]).unwrap_or(0),
                    ],
                });
            }
            transport::observe(&mut ctx, op, &v)?
        };
        drop(ctx);
        packet.set_json(serde_json::to_string(&v)?);
        Ok(outputs)
    }
}
