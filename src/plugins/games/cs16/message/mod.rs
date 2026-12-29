mod datagram;
mod types;

use super::{Game, goldsrc::state::State};
use crate::client::prelude::*;

pub(super) use types::Batch;

pub(super) struct ChannelProcessor;

impl Processor for ChannelProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        let epoch = ctx.get::<State>().map_or(0, |s| s.epoch);
        ctx.insert(State {
            epoch,
            ..Default::default()
        });
        ctx.insert(Game::default());
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        // The channel header has no opcode. Decode first so Capture::commit
        // sees SVC_SERVERINFO even behind a print or another service.
        Ok(match opcode {
            PacketOpcode::None => vec![Box::new(datagram::Handler)],
            _ => vec![],
        })
    }
}

// PacketHandler is asynchronous, but a service cannot await a new packet
// to find its end. Each handler reads the local batch through one synchronous
// decoder. Only game DLL handlers receive the Counter-Strike state.
macro_rules! command_handler {
    ($packet:ty) => {
        $crate::plugins::games::cs16::message::command_handler!(|input, _state| input.value::<$packet>());
    };
    (|$input:ident, $state:ident $(, $game:ident)?| $body:expr) => {
        pub(super) struct Handler;

        impl Handler {
            fn decode(
                $input: &mut $crate::plugins::games::cs16::goldsrc::stream::Stream,
                $state: &mut $crate::plugins::games::cs16::goldsrc::state::State,
                $($game: &mut $crate::plugins::games::cs16::Game,)?
            ) -> anyhow::Result<serde_json::Value> {
                $body
            }
        }

        #[async_trait::async_trait]
        impl $crate::client::packet::PacketHandler for Handler {
            async fn handle(
                &mut self,
                _: &mut $crate::client::Packet,
                context: $crate::client::SharedContext,
            ) -> anyhow::Result<Vec<$crate::client::HandlerOutput>> {
                let mut ctx = context.write().await;
                let batch = ctx.get_mut::<$crate::plugins::games::cs16::message::Batch>()
                    .ok_or_else(|| anyhow::anyhow!("GoldSrc command outside a datagram"))?;
                $(let $game = &mut batch.game;)?
                batch.value = Self::decode(&mut batch.input, &mut batch.engine, $($game,)?)?;
                Ok(vec![])
            }
        }
    };
}

pub(super) use command_handler;
