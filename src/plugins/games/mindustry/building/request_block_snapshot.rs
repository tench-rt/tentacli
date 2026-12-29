use std::ops::Bound::{Excluded, Unbounded};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use binrw::BinWrite;
use serde::Serialize;
use tokio::time::Instant;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::network::{Live, PacketSerializer};
use crate::plugins::games::mindustry::opcodes::Opcode;
use crate::plugins::games::mindustry::world::World;

// NetServer.requestBlockSnapshot(player, pos) gets the player from the connection.
// The request is an unreliable client RPC. The response is a normal BLOCK_SNAPSHOT.
#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_BLOCK_SNAPSHOT)]
#[opcode(U8(Opcode::REQUEST_BLOCK_SNAPSHOT))]
#[bw(big)]
struct Outgoing {
    // Point2.pack of the building center. No block, team or player ID follows.
    tile: u32,
}

pub struct Requests {
    pub next: Instant,
    pinned: AtomicU64,
    cursor: u64,
    prefer_pin: bool,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            next: Instant::now(),
            pinned: AtomicU64::default(),
            cursor: 0,
            prefer_pin: true,
        }
    }
}

impl Requests {
    // The pinned Object Observer card is inspected on context updates. Consume this
    // hint once so closing a card also stops prioritizing its tile.
    pub fn prioritize(&self, id: u64) {
        self.pinned.store(id, Ordering::Relaxed);
    }

    fn select(&self, world: &World) -> Option<(u64, bool)> {
        let player = world.objects.get(&u64::from(world.player_id?))?;
        let team = player["team"].as_u64()?;
        let owned = |id: &u64| world.objects.get(id).is_some_and(|row| row["team"] == team);
        let pin = self.pinned.swap(0, Ordering::Relaxed);
        if self.prefer_pin && world.logistics.contains(&pin) && owned(&pin) {
            return Some((pin, true));
        }
        let after = world.logistics.range((Excluded(self.cursor), Unbounded));
        let before = world.logistics.range(..=self.cursor);
        after
            .chain(before)
            .copied()
            .find(owned)
            .map(|id| (id, false))
    }

    pub fn datagram(ctx: &mut CtxMap) -> anyhow::Result<Option<Vec<u8>>> {
        let selected = ctx
            .get::<Live>()
            .and_then(|live| live.requests.select(ctx.get::<World>()?));
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(None);
        };
        // Local observer budget, independent of world size and server tick rate.
        // Alternate a pinned tile with the round-robin scan. Never catch up in bursts.
        live.requests.next = Instant::now() + Duration::from_millis(250);
        let Some((id, prioritized)) = selected else {
            return Ok(None);
        };
        if !prioritized {
            live.requests.cursor = id;
        }
        live.requests.prefer_pin = !prioritized;
        let packet = Outgoing { tile: id as u32 }.pack()?;
        let frame = PacketSerializer.serialize(&packet, ctx)?;
        // Arc UDP has its own datagram boundary. Drop the TCP length prefix.
        Ok(Some(frame[2..].to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::mindustry::objects::building_id;
    use serde_json::json;

    #[test]
    fn mindustry_snapshot_requests_rotate_owned_tiles_and_consume_pin_hints() {
        let mut world = World {
            player_id: Some(0),
            ..World::default()
        };
        world.objects.insert(0, json!({"team":1}));
        let ids = [building_id(0), building_id(1), building_id(2)];
        for (i, id) in ids.into_iter().enumerate() {
            world.logistics.insert(id);
            world
                .objects
                .insert(id, json!({"team":if i == 1 {2} else {1}}));
        }
        let mut requests = Requests::default();
        requests.prioritize(ids[1]); // Other team
        assert_eq!(requests.select(&world), Some((ids[0], false)));
        requests.prioritize(ids[2]);
        assert_eq!(requests.select(&world), Some((ids[2], true)));
        assert_eq!(requests.select(&world), Some((ids[0], false))); // Pin hint is consumed
        requests.cursor = ids[0];
        requests.prefer_pin = false;
        requests.prioritize(ids[0]);
        assert_eq!(requests.select(&world), Some((ids[2], false)));
        requests.cursor = ids[2];
        assert_eq!(requests.select(&world), Some((ids[0], false)));
        world.player_id = None;
        assert_eq!(requests.select(&world), None);
    }
}
