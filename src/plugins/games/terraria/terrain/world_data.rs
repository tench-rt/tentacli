use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::connection::{Live, Phase};
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::World;
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Time in ticks since dawn/dusk. Bits 0, 1 and 2 mean day, blood moon
    // and eclipse. All positions/layer boundaries here use 16-pixel tiles.
    time: i32,
    time_flags: u8,
    moon_phase: u8,
    width: i16,
    height: i16,
    spawn_x: i16,
    spawn_y: i16,
    surface: i16,
    rock_layer: i16,
    world_id: i32,
    world_name: Text,
    // 0 Classic, 1 Expert, 2 Master, 3 Journey.
    mode: u8,
    unique_id: [u8; 16],
    generator_version: u64,
    moon_type: u8,
    // PC 329: thirteen surface backgrounds, three underground styles.
    backgrounds: [u8; 16],
    wind: f32,
    cloud_count: u8,
    tree_boundaries: [i32; 3],
    tree_styles: [u8; 4],
    cave_boundaries: [i32; 3],
    cave_styles: [u8; 4],
    // TreeTopsInfo.SyncSend emits one variation for each of the 13 areas.
    tree_tops: [u8; 13],
    rain: f32,
    // NetMessage.SendData(7): boss progress and event/seed flags. First
    // byte bit 4 is Hardmode, second byte bit 5 selects Crimson.
    progress: [u8; 11],
    sundial_cooldown: u8,
    moondial_cooldown: u8,
    // Copper through Adamantite tile types. -1 indicates an unset tier.
    ores: [i16; 7],
    invasion: i8,
    lobby_id: u64,
    sandstorm: f32,
    // ExtraSpawnPointManager.Write has its own count before dungeon coordinates.
    spawn_count: u8,
    #[br(count = spawn_count)]
    extra_spawns: Vec<[i16; 2]>,
    dungeon_x: i16,
    dungeon_y: i16,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SPAWN_TILE_DATA)]
#[opcode(U8(Opcode::SPAWN_TILE_DATA))]
#[bw(little)]
struct SpawnTileData {
    // No bed or team spawn. The server selects sections around world spawn.
    bed_x: i32,
    bed_y: i32,
    team: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let data = Incoming::unpack(packet)?;
        let mut ctx = context.write().await;
        let world = ctx.entry::<World>().or_default();
        let changed = world.identity != Some(data.unique_id);
        if changed {
            world.reset();
            world.identity = Some(data.unique_id);
        }
        let status = super::WorldStatus {
            progress: data.progress,
            time_flags: data.time_flags,
            raining: data.rain > 0.0,
            sandstorm: data.sandstorm > 0.0,
            invasion: data.invasion,
            mode: data.mode,
            spawn: (data.spawn_x, data.spawn_y),
        };
        // Clock, wind and cloud updates arrive in the same full WorldData
        // packet as real changes to boss progression and world events.
        let repeated = world.status.replace(status) == Some(status);
        let mut row = serde_json::to_value(&data)?;
        row["change"] = if changed {
            "loaded"
        } else if repeated {
            "unchanged"
        } else {
            "updated"
        }
        .into();
        row["hardmode"] = (data.progress[0] & 16 != 0).into();
        packet.set_json(serialize_packet_json(&row)?);
        if changed {
            crate::client::plugin::notify_observer(super::super::PLUGIN_LABEL, &ctx);
        }
        // The server sends WorldData again when SpawnTileData arrives and
        // throughout the session. Only the first response should request sections.
        if let Some(live) = ctx.get_mut::<Live>()
            && let Phase::World(slot) = live.phase
        {
            live.phase = Phase::Sections(slot);
            return Ok(vec![HandlerOutput::Packets(vec![
                SpawnTileData {
                    bed_x: -1,
                    bed_y: -1,
                    team: 0,
                }
                .pack()?,
            ])]);
        }
        Ok(vec![])
    }
}
