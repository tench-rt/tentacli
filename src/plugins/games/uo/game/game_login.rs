use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::FixedString;
use crate::plugins::games::uo::login::RelayKey;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(GAME_SEED)]
#[opcode(PacketOpcode::None)]
#[bw(big)]
struct GameSeed {
    seed: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(GAME_LOGIN)]
#[opcode(U8(Opcode::GAME_LOGIN))]
#[bw(big)]
struct Outgoing {
    key: u32,
    account_name: FixedString<30>,
    password: FixedString<30>,
}

pub struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: Arc<RwLock<CtxMap>>) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = context.read().await;
        let config = Config::get(&ctx)?;
        anyhow::ensure!(ctx.get::<RelayKey>().is_some(), "Missing UO relay key");

        let seed = GameSeed { seed: 0 }.pack()?;
        let login = Outgoing {
            key: 0,
            account_name: FixedString::new(&config.connection.account_name)?,
            password: FixedString::new("<redacted>")?,
        }
        .pack()?;
        Ok(vec![packets(vec![seed, login])])
    }
}
