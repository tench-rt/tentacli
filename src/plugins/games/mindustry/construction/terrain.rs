use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::world::{Terrain, World};

pub(super) async fn change(
    packet: &mut Packet,
    context: SharedContext,
    edit: impl FnOnce(&mut Terrain) + Send + Sync + 'static,
) -> anyhow::Result<Vec<HandlerOutput>> {
    decode::describe(packet, context, None).await?;
    Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
        Some(Box::new(move |ctx| {
            if let Some(world) = ctx.get_mut::<World>() {
                edit(&mut world.terrain);
            }
        })),
    )])])
}
