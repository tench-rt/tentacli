use async_trait::async_trait;
use binrw::{BinRead, BinResult, Endian};
use serde::Serialize;
use std::io::{Cursor, Read, Seek};
use std::mem::size_of;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::enum_field;
use crate::plugins::games::wow::wotlk::opcodes::Opcode;
use crate::plugins::games::wow::wotlk::realm::object::ObjectMap;
use crate::plugins::games::wow::wotlk::realm::object::lifecycle::{
    ObjectLifecycleRegistry, now_millis,
};
use crate::plugins::games::wow::wotlk::realm::object::types::movement::{
    MovementFlags, Point3D, SplineFacing, SplineFlags, SplineInfo,
};
use crate::plugins::games::wow::wotlk::realm::object::types::packed_guid::PackedGuid;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little, import(on_transport: bool))]
struct Incoming {
    guid: PackedGuid,
    // SMSG_MONSTER_MOVE_TRANSPORT adds a packed transport GUID and signed
    // seat (-1 for an unseated passenger) before the common spline header.
    #[br(if(on_transport))]
    #[serde(skip_serializing_if = "Option::is_none")]
    transport_guid: Option<PackedGuid>,
    #[br(if(on_transport))]
    #[serde(skip_serializing_if = "Option::is_none")]
    transport_seat: Option<i8>,
    placeholder: u8,
    start_point: Point3D,
    spline_id: u32,

    move_type: MonsterMoveType,

    #[br(if(move_type == MonsterMoveType::FacingTarget))]
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<u64>,

    #[br(if(move_type == MonsterMoveType::FacingAngle))]
    #[serde(skip_serializing_if = "Option::is_none")]
    angle: Option<f32>,

    #[br(if(move_type == MonsterMoveType::FacingSpot))]
    #[serde(skip_serializing_if = "Option::is_none")]
    facing_point: Option<Point3D>,

    #[br(if(move_type != MonsterMoveType::Stop))]
    #[serde(skip_serializing_if = "Option::is_none")]
    spline_flags: Option<SplineFlags>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| f.contains(SplineFlags::ANIMATION))
        ))]
    #[serde(skip_serializing_if = "Option::is_none")]
    animation_id: Option<u8>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| f.contains(SplineFlags::ANIMATION))
        ))]
    #[serde(skip_serializing_if = "Option::is_none")]
    parabolic_start_time: Option<i32>,

    #[br(if(move_type != MonsterMoveType::Stop))]
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<u32>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| f.contains(SplineFlags::PARABOLIC))
        ))]
    #[serde(skip_serializing_if = "Option::is_none")]
    vertical_acceleration: Option<f32>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| f.contains(SplineFlags::PARABOLIC))
        ))]
    #[serde(skip_serializing_if = "Option::is_none")]
    animation_start_time: Option<i32>,
    #[br(if(move_type != MonsterMoveType::Stop))]
    #[serde(skip_serializing_if = "Option::is_none")]
    path_size: Option<u32>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| !f.is_catmull_rom())
        ))]
    #[serde(skip_serializing_if = "Option::is_none")]
    destination_point: Option<Point3D>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| !f.is_catmull_rom())
            && path_size.is_some_and(|count| count > 1)
        ))]
    // The destination is sent separately. A direct move has no packed offsets.
    #[br(count = path_size.unwrap_or_default().saturating_sub(1))]
    #[serde(skip_serializing_if = "Option::is_none")]
    linear_path: Option<Vec<LinearPoint3D>>,

    #[br(if(
            move_type != MonsterMoveType::Stop
            && spline_flags
                .as_ref()
                .is_some_and(|f| f.is_catmull_rom())
        ))]
    #[br(count = path_size.unwrap_or_default())]
    #[serde(skip_serializing_if = "Option::is_none")]
    catmull_points: Option<Vec<Point3D>>,
}

impl Incoming {
    fn into_spline(self) -> Option<SplineInfo> {
        // A stop ends after the move type. Its start point is the actual stop position.
        let mut flags = self.spline_flags?;
        let mut path = vec![self.start_point];
        if let Some(points) = self.catmull_points {
            path.extend(points);
        } else {
            path.extend(self.linear_path.into_iter().flatten().map(|point| point.0));
            path.push(self.destination_point?);
        }

        // MONSTER_MOVE encodes final facing in the move type, UPDATE_OBJECT in the flags.
        let facing = match self.move_type {
            MonsterMoveType::FacingTarget => {
                flags.insert(SplineFlags::FINAL_TARGET);
                self.target.map(SplineFacing::Target)
            }
            MonsterMoveType::FacingAngle => {
                flags.insert(SplineFlags::FINAL_ANGLE);
                self.angle.map(SplineFacing::Angle)
            }
            MonsterMoveType::FacingSpot => {
                flags.insert(SplineFlags::FINAL_POINT);
                self.facing_point.map(SplineFacing::Point)
            }
            _ => None,
        };
        // Cyclic splines have no final destination in the WotLK movement block.
        let destination = if flags.contains(SplineFlags::CYCLIC) {
            Point3D::default()
        } else {
            *path.last()?
        };
        Some(SplineInfo {
            spline_flags: flags,
            facing,
            duration: self.duration?,
            spline_id: self.spline_id,
            duration_mod: 1.0,
            duration_mod_next: 1.0,
            vertical_acceleration: self.vertical_acceleration.unwrap_or_default(),
            parabolic_start_time: self
                .animation_start_time
                .or(self.parabolic_start_time)
                .unwrap_or_default(),
            nodes_count: path.len() as u32,
            path,
            evaluation_mode: u8::from(flags.is_catmull_rom()),
            final_destination: destination,
            ..Default::default()
        })
    }
}

pub struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let transport = matches!(
            packet.metadata.opcode,
            PacketOpcode::U16(Opcode::SMSG_MONSTER_MOVE_TRANSPORT)
        );
        let mut incoming =
            Incoming::read_args(&mut Cursor::new(&packet.content.body), (transport,))?;
        packet.set_offset_info(incoming.extract_metadata());
        let guid = incoming.guid;
        let updated_at = now_millis();
        let start = incoming.start_point;

        if let (Some(offsets), Some(dest)) =
            (incoming.linear_path.as_mut(), incoming.destination_point)
        {
            // Only intermediate nodes are packed relative to the midpoint.
            let middle = Point3D {
                x: (start.x + dest.x) * 0.5,
                y: (start.y + dest.y) * 0.5,
                z: (start.z + dest.z) * 0.5,
            };

            for (index, LinearPoint3D(point)) in offsets.iter_mut().enumerate() {
                // One little-endian word holds three signed quarter-unit offsets.
                let path = format!("linear_path/{index}");
                if let Some(word) = packet.field_bits(&path) {
                    for (axis, range) in [("x", 0..11), ("y", 11..22), ("z", 22..32)] {
                        let key = format!("{path}/{axis}");
                        let bits = word.start + range.start..word.start + range.end;
                        packet
                            .metadata
                            .offsets_info
                            .insert(key.clone(), MetadataValue::from_bits(&bits));
                        packet.metadata.bit_ranges.insert(key, bits);
                    }
                }
                point.x = middle.x - point.x;
                point.y = middle.y - point.y;
                point.z = middle.z - point.z;
            }
        }
        packet.set_json(serialize_packet_json(&incoming)?);
        // Deck-relative coordinates cannot replace an object's world position.
        if transport {
            return Ok(vec![]);
        }

        let spline = incoming.into_spline();
        Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
            Some(Box::new(move |ctx: &mut CtxMap| {
                apply_monster_move(ctx, guid, start, spline, updated_at);
            })),
        )])])
    }
}

fn apply_monster_move(
    ctx: &mut CtxMap,
    guid: PackedGuid,
    start: Point3D,
    spline: Option<SplineInfo>,
    updated_at: u64,
) {
    {
        let Some(objects) = ctx.get_mut::<ObjectMap>() else {
            return;
        };

        let Some(object) = objects.get_mut(&guid) else {
            return;
        };

        // The server confirms the origin, not arrival at the end of the spline.
        let movement = object.movement.get_or_insert_with(Default::default);
        let info = movement.movement_info.get_or_insert_with(Default::default);
        info.location.point = start;
        let moving = MovementFlags::FORWARD | MovementFlags::SPLINE_ENABLED;
        if let Some(route) = &spline {
            info.movement_flags.set(
                MovementFlags::WALKING,
                route.spline_flags.contains(SplineFlags::WALKMODE),
            );
            info.movement_flags
                .set(moving, route.path.iter().any(|point| *point != start));
        } else {
            info.movement_flags.remove(moving);
        }
        movement.spline_info = spline;
    }

    if let Some(registry) = ctx.get_mut::<ObjectLifecycleRegistry>()
        && let Some(lifecycle) = registry.get_mut(&guid)
    {
        lifecycle.mark_updated(updated_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::BinWrite;
    use std::collections::BTreeMap;

    use crate::plugins::games::wow::wotlk::realm::object::lifecycle::ObjectLifecycle;
    use crate::plugins::games::wow::wotlk::realm::object::types::update_data::ObjectTypeMask;
    use crate::plugins::games::wow::wotlk::realm::object::{Object, ObjectTypeId};

    const WYRM: PackedGuid = PackedGuid(0xF130_003B_AA00_D6A3);

    fn movement_packet(start: [f32; 3], id: u32, kind: u8) -> Packet {
        let mut packet = Packet::default();
        let body = &mut packet.content.body;
        WYRM.write_le(&mut std::io::Cursor::new(&mut *body))
            .unwrap();
        body.push(0);
        body.extend(start.into_iter().flat_map(f32::to_le_bytes));
        body.extend(id.to_le_bytes());
        body.push(kind);
        packet
    }

    async fn dispatch(ctx: &mut CtxMap, packet: &mut Packet) {
        let mut outputs = Handler.handle(packet, Default::default()).await.unwrap();
        let Some(HandlerOutput::Requests(mut requests)) = outputs.pop() else {
            panic!("expected a context update");
        };
        let Some(Request::SetContext(Some(update))) = requests.pop() else {
            panic!("missing monster movement");
        };
        update(ctx);
    }

    fn unit_object(guid: PackedGuid) -> Object {
        Object {
            guid,
            object_type_id: ObjectTypeId::Unit,
            object_type_mask: ObjectTypeMask::OBJECT | ObjectTypeMask::UNIT,
            movement: None,
            object_fields: BTreeMap::new(),
            unit_fields: BTreeMap::new(),
            player_fields: BTreeMap::new(),
            item_fields: BTreeMap::new(),
            container_fields: BTreeMap::new(),
            game_object_fields: BTreeMap::new(),
            dynamic_object_fields: BTreeMap::new(),
            corpse_fields: BTreeMap::new(),
        }
    }

    #[test]
    fn monster_move_updates_spline_path_and_lifecycle() {
        let guid = PackedGuid(102);
        let mut ctx = CtxMap::default();

        let mut objects = ObjectMap::default();
        objects.insert(guid, unit_object(guid));
        ctx.insert(objects);

        let mut registry = ObjectLifecycleRegistry::default();
        registry.insert(guid, ObjectLifecycle::created(100));
        ctx.insert(registry);

        let path = vec![
            Point3D {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            Point3D {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
        ];

        let spline = SplineInfo {
            path: path.clone(),
            ..Default::default()
        };
        apply_monster_move(&mut ctx, guid, path[0], Some(spline), 275);

        let object = &ctx.get::<ObjectMap>().unwrap()[&guid];
        assert_eq!(
            object
                .movement
                .as_ref()
                .and_then(|movement| movement.spline_info.as_ref())
                .map(|spline| spline.path.as_slice()),
            Some(path.as_slice())
        );

        let lifecycle = &ctx.get::<ObjectLifecycleRegistry>().unwrap()[&guid];
        assert_eq!(lifecycle.created_at(), 100);
        assert_eq!(lifecycle.updated_at(), 275);
    }

    #[tokio::test]
    async fn direct_movement_and_stop_reach_the_viewer_and_observer() {
        let mut ctx = CtxMap::default();
        ctx.insert(ObjectMap::from([(WYRM, unit_object(WYRM))]));
        let source = super::super::source();
        let initial = (source.inspect)(&ctx, WYRM.0).unwrap();
        let start = [10264.4, -6352.73, 28.4];
        let mut packet = movement_packet(start, 87, 0);
        let body = &mut packet.content.body;
        body.extend(SplineFlags::WALKMODE.bits().to_le_bytes());
        body.extend(1500_u32.to_le_bytes());
        body.extend(1_u32.to_le_bytes());
        body.extend(
            [10267.0_f32, -6352.0, 29.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        dispatch(&mut ctx, &mut packet).await;
        let changed = (source.inspect)(&ctx, WYRM.0).unwrap();
        assert_ne!(initial, changed);
        assert_eq!(changed["position"]["x"], start[0]);
        assert_eq!(changed["destination"]["x"], 10267.0);
        assert_eq!(changed["spline"]["id"], 87);
        assert_eq!(changed["spline"]["duration_ms"], 1500);
        assert!(changed.get("movement").is_none());
        assert!(changed.get("path").is_none());
        assert_eq!((source.list)(&ctx)[0].position, Some(start));
        let movement = ctx.get::<ObjectMap>().unwrap()[&WYRM]
            .movement
            .as_ref()
            .unwrap();
        let spline = movement.spline_info.as_ref().unwrap();
        assert_eq!(spline.spline_id, 87);
        assert_eq!(spline.duration, 1500);
        assert_eq!(spline.path.len(), 2);
        assert_eq!(spline.final_destination.x, 10267.0);
        assert!(
            movement
                .movement_info
                .as_ref()
                .unwrap()
                .movement_flags
                .contains(MovementFlags::SPLINE_ENABLED)
        );

        let stop = [10265.5, -6352.5, 28.5];
        let mut packet = movement_packet(stop, 88, 1);
        dispatch(&mut ctx, &mut packet).await;
        assert!(!packet.content.json.contains("path_size"));
        assert!(!packet.metadata.offsets_info.contains_key("path_size"));
        assert_eq!((source.list)(&ctx)[0].position, Some(stop));
        let stopped = (source.inspect)(&ctx, WYRM.0).unwrap();
        assert_eq!(stopped["position"]["x"], stop[0]);
        assert!(stopped.get("spline").is_none());
        assert!(stopped.get("destination").is_none());
        let movement = ctx.get::<ObjectMap>().unwrap()[&WYRM]
            .movement
            .as_ref()
            .unwrap();
        assert!(movement.spline_info.is_none());
        assert_eq!(
            movement.movement_info.as_ref().unwrap().movement_flags,
            MovementFlags::WALKING
        );
    }

    #[tokio::test]
    async fn catmull_and_packed_paths_replace_the_previous_route() {
        let mut ctx = CtxMap::default();
        ctx.insert(ObjectMap::from([(WYRM, unit_object(WYRM))]));
        let mut packet = movement_packet([1.0, 2.0, 3.0], 91, 4);
        let body = &mut packet.content.body;
        body.extend(1.5_f32.to_le_bytes());
        body.extend(SplineFlags::FLYING.bits().to_le_bytes());
        body.extend(750_u32.to_le_bytes());
        body.extend(2_u32.to_le_bytes());
        body.extend(
            [3.0_f32, 4.0, 5.0, 6.0, 7.0, 8.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        dispatch(&mut ctx, &mut packet).await;
        let movement = ctx.get::<ObjectMap>().unwrap()[&WYRM]
            .movement
            .as_ref()
            .unwrap();
        let spline = movement.spline_info.as_ref().unwrap();
        assert_eq!(spline.path.len(), 3);
        assert_eq!(spline.path[1].y, 4.0);
        assert_eq!(spline.final_destination.z, 8.0);
        assert_eq!(spline.facing, Some(SplineFacing::Angle(1.5)));
        assert!(spline.spline_flags.contains(SplineFlags::FINAL_ANGLE));

        let mut packet = movement_packet([2.0, 3.0, 4.0], 92, 0);
        let body = &mut packet.content.body;
        body.extend(0_u32.to_le_bytes());
        body.extend(2000_u32.to_le_bytes());
        body.extend(2_u32.to_le_bytes());
        body.extend([6.0_f32, 7.0, 8.0].into_iter().flat_map(f32::to_le_bytes));
        body.extend(4_u32.to_le_bytes());
        dispatch(&mut ctx, &mut packet).await;
        let movement = ctx.get::<ObjectMap>().unwrap()[&WYRM]
            .movement
            .as_ref()
            .unwrap();
        let spline = movement.spline_info.as_ref().unwrap();
        assert_eq!(spline.spline_id, 92);
        assert!(spline.facing.is_none());
        assert_eq!(spline.path.len(), 3);
        assert_eq!(
            spline.path[1],
            Point3D {
                x: 3.0,
                y: 5.0,
                z: 6.0
            }
        );
        assert_eq!(spline.final_destination.x, 6.0);
        let json: serde_json::Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(json["linear_path"].as_array().unwrap().len(), 1);
        assert_eq!(json["linear_path"][0]["x"], 3.0);
        let start = (packet.content.body.len() - 4) * 8;
        assert_eq!(
            packet.field_bits("linear_path/0/x"),
            Some(start..start + 11)
        );
        assert_eq!(
            packet.field_bits("linear_path/0/y"),
            Some(start + 11..start + 22)
        );
        assert_eq!(
            packet.field_bits("linear_path/0/z"),
            Some(start + 22..start + 32)
        );
        let state = (super::super::source().inspect)(&ctx, WYRM.0).unwrap();
        assert_eq!(state["spline"]["flags"], "NONE");
        assert_eq!(state["path"][1]["x"], 3.0);
    }

    #[tokio::test]
    async fn cyclic_route_has_nodes_but_no_destination() {
        let mut ctx = CtxMap::default();
        ctx.insert(ObjectMap::from([(WYRM, unit_object(WYRM))]));
        let mut packet = movement_packet([1.0, 2.0, 3.0], 93, 0);
        let body = &mut packet.content.body;
        body.extend(
            (SplineFlags::CYCLIC | SplineFlags::CATMULLROM)
                .bits()
                .to_le_bytes(),
        );
        body.extend(2000_u32.to_le_bytes());
        body.extend(2_u32.to_le_bytes());
        body.extend(
            [3.0_f32, 4.0, 5.0, 6.0, 7.0, 8.0]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
        dispatch(&mut ctx, &mut packet).await;
        let state = (super::super::source().inspect)(&ctx, WYRM.0).unwrap();
        assert_eq!(state["path"][2]["z"], 8.0);
        assert!(state.get("destination").is_none());
    }
}

enum_field! {
    enum MonsterMoveType: u8 {
        Normal = 0,
        Stop = 1,
        FacingSpot = 2,
        FacingTarget = 3,
        FacingAngle = 4,
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(transparent)]
pub struct LinearPoint3D(pub Point3D);

impl BinRead for LinearPoint3D {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        _endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<Self> {
        let packed: u32 = u32::read_options(reader, Endian::Little, ())?;

        // Extract raw fields
        let raw_x = (packed & 0x7FF) as i32; // 11 bits
        let raw_y = ((packed >> 11) & 0x7FF) as i32; // 11 bits
        let raw_z = ((packed >> 22) & 0x3FF) as i32; // 10 bits

        // Sign-extend
        let sx = sign_extend(raw_x, 11);
        let sy = sign_extend(raw_y, 11);
        let sz = sign_extend(raw_z, 10);

        // Scale back to float (step = 0.25)
        let offset = Point3D {
            x: sx as f32 * 0.25,
            y: sy as f32 * 0.25,
            z: sz as f32 * 0.25,
        };

        Ok(LinearPoint3D(offset))
    }
}

impl CalculateMetadata for LinearPoint3D {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let size = size_of::<u32>();

        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                size,
                offset: ctx.offset,
            },
        );

        ctx.offset += size;
        ctx
    }
}

fn sign_extend(value: i32, bits: u32) -> i32 {
    let shift = 32 - bits;
    (value << shift) >> shift
}
