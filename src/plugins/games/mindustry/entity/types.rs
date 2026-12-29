use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::{Fields, Snapshot, Text};
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::unit;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Entity {
    // Live Groups.sync key shared with hiddenSnapshot and removal messages.
    object_id: u32,
    // Generated entity serializer ID. A unit type or a block type is a separate content ID.
    class_id: u8,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub struct Player {
    // Server-granted player administrator state.
    pub admin: u8,
    // Player input requesting boosted movement. Actual flight height is on the unit.
    pub boosting: u8,
    // Name and cursor tint in RGBA8888 order.
    pub color: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub struct PlayerState {
    // Player cursor in world space. This can be far from the controlled unit.
    mouse_x: f32,
    mouse_y: f32,
    name: Text,
    // Block being previewed for placement. -1 clears the selection.
    selected_block: i16,
    // Orientation of the placement preview in quarter turns.
    selected_rotation: i32,
    // Player fire input. Each weapon mount reports its own firing state.
    shooting: u8,
    // Owning Team.id for this player.
    team: u8,
    // Set while the player is entering chat text.
    typing: u8,
    // Tag 0 means no unit, 1 a controlled block by packed position and 2 a unit by sync ID.
    pub controlled: unit::Reference,
    // Player position in world units. Keep separate from mouse_x and mouse_y.
    x: f32,
    y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Fire {
    // Total burn duration in ticks. The separate time field is elapsed age.
    lifetime: f32,
    // Cell that is burning, packed as X in the high 16 bits and Y in the low 16.
    tile: u32,
    // Elapsed fire time in simulation ticks.
    time: f32,
    x: f32,
    y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Puddle {
    // Quantity of liquid in this puddle, which can be fractional.
    amount: f32,
    // Liquid content ID for the current map. TypeIO.writeLiquid reserves -1 for null.
    liquid: i16,
    // Cell holding the puddle. Its visual center follows as X/Y world coordinates.
    tile: u32,
    x: f32,
    y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Weather {
    // Ticks until the next weather status application (Weather.updateEffect).
    effect_timer: f32,
    // Strength of the weather effect, clamped to 0..1 at creation.
    intensity: f32,
    // Remaining duration in simulation ticks.
    life: f32,
    // Fade amount for visuals and sound, separate from gameplay intensity.
    opacity: f32,
    // Weather content ID determining which effect runs.
    weather: u16,
    // Wind vector in the X/Y plane. The following X/Y pair is the entity position.
    wind_x: f32,
    wind_y: f32,
    x: f32,
    y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Label {
    // WorldLabelComp style bits 0..4 select background, outline, left alignment, right
    // alignment and automatic scaling.
    flags: u8,
    // Text scale multiplier. 1 uses the default size.
    font_size: f32,
    // Optional sync ID of the entity carrying this label. -1 means no parent.
    parent: i32,
    text: Text,
    // World position for a free label or offsets from the parent when attached.
    x: f32,
    y: f32,
    // Render layer that orders the label against other graphics.
    z: f32,
}

pub fn read_saved_effect(
    fields: &mut Fields<'_>,
    prefix: &str,
    class: u8,
    world: &World,
    row: &mut Value,
) -> Result<Option<&'static str>> {
    let revision = fields.field::<u16>(&format!("{prefix}revision"))?;
    row["revision"] = revision.into();
    let expected = if class == 14 { 2 } else { 1 };
    if revision != expected {
        return Ok(None);
    }
    effect(fields, prefix, class, world, row).map(Some)
}

fn effect(
    fields: &mut Fields<'_>,
    prefix: &str,
    class: u8,
    world: &World,
    row: &mut Value,
) -> Result<&'static str> {
    Ok(match class {
        10 => {
            fields.append::<Fire>(prefix, row)?;
            "Fire"
        }
        13 => {
            fields.append::<Puddle>(prefix, row)?;
            "Puddle"
        }
        14 => {
            let weather = fields.append::<Weather>(prefix, row)?;
            row["name"] = json!(world.name(7, weather.weather));
            "Weather"
        }
        35 => {
            let label = fields.append::<Label>(prefix, row)?;
            row["name"] = json!(label.text);
            "Label"
        }
        _ => anyhow::bail!("Unsupported effect class {class}"),
    })
}

pub(super) async fn read_rows(
    packet: &mut Packet,
    context: SharedContext,
    single: bool,
) -> Result<Vec<HandlerOutput>> {
    let mut fields = Fields::new(&packet.content.body);
    // TypeIO.writeUnitContainer is a single sync entity without a batch header.
    let (count, mut data) = if single {
        (1, json!({}))
    } else {
        let header = Snapshot::read_header(&mut fields)?;
        (header.count, serde_json::to_value(header)?)
    };
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    let mut rows = vec![];
    for i in 0..count {
        let prefix = format!("entities/{i}/");
        let header = fields.record::<Entity>(&prefix)?;
        let class = header.class_id;
        let mut row = serde_json::to_value(&header)?;
        let kind = match class {
            12 => {
                fields.append::<Player>(&prefix, &mut row)?;
                let player = fields.append::<PlayerState>(&prefix, &mut row)?;
                player.controlled.identify(&mut row);
                "Player"
            }
            10 | 13 | 14 | 35 => effect(&mut fields, &prefix, class, world, &mut row)?,
            0 | 2..=5 | 16..=21 | 23 | 24 | 26 | 29..=33 | 36 | 39 | 43 | 45 | 46 | 49 => {
                if !unit::read(&mut fields, &prefix, class, world, &mut row, false, 0)? {
                    // Payloads include arbitrary building/unit save formats. There
                    // is no length to skip. Keep earlier complete entities only.
                    data["undecoded_class"] = class.into();
                    data["undecoded_from"] = i.into();
                    break;
                }
                "Unit"
            }
            _ => {
                data["undecoded_class"] = class.into();
                data["undecoded_from"] = i.into();
                break;
            }
        };
        row["kind"] = kind.into();
        // NetClient.readSyncEntity and TypeIO.readUnitContainer both consume
        // readSync before deciding whether to add the entity. There is no row
        // length to skip. Keep stale data in Packets only.
        if world.retired.contains(&header.object_id) {
            row["stale"] = true.into();
            row["change"] = "unchanged".into();
        } else {
            objects::observe(world, &mut row);
        }
        rows.push(row);
    }
    if data.get("undecoded_from").is_some() {
        let prefix = format!("entities/{}/", rows.len());
        fields.offsets.retain(|key, _| !key.starts_with(&prefix));
    } else {
        ensure!(
            fields.remaining() == 0,
            "Trailing Mindustry entity bytes: {}",
            fields.remaining()
        );
    }
    data["entities"] = Value::Array(rows);
    packet.set_offset_info(fields.offsets);
    packet.set_json(serialize_packet_json(&data)?);
    let Value::Array(rows) = data["entities"].take() else {
        unreachable!()
    };
    Ok(vec![objects::update(rows)])
}
