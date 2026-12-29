use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Fields;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Damage {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    tile: u32,
    // New absolute hit points. Reinterpret the second 32-bit word as a float, without
    // converting its numeric value.
    health: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        // NetServer stores pairs of tile position and floatToRawIntBits(health)
        // in an IntSeq. Its length counts integers rather than buildings.
        let ints = fields.field::<u32>("integers")?;
        ensure!(
            ints.is_multiple_of(2)
                && ints as usize == fields.remaining() / 4
                && fields.remaining().is_multiple_of(4),
            "Invalid building health batch"
        );
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut rows = vec![];
        for i in 0..ints / 2 {
            let damage = fields.record::<Damage>(&format!("buildings/{i}/"))?;
            let mut row = serde_json::to_value(&damage)?;
            objects::building(&mut row, damage.tile);
            objects::observe(world, &mut row);
            rows.push(row);
        }
        packet.set_offset_info(fields.offsets);
        packet.set_json(serialize_packet_json(
            &json!({"integers":ints,"buildings":rows}),
        )?);
        Ok(vec![objects::update(rows)])
    }
}
