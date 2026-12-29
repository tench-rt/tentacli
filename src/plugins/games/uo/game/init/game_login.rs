use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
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
    // First four bytes of the game connection, without an opcode. The writer substitutes the
    // relay value in its private send buffer.
    seed: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(GAME_LOGIN)]
#[opcode(U8(Opcode::GAME_LOGIN))]
#[bw(big)]
struct Outgoing {
    // Relay token repeated in GAME_LOGIN. A zero placeholder keeps it out of the packet view.
    key: u32,
    // Fixed-width login name, followed by a second 30-byte field.
    account_name: FixedString<30>,
    // Redacted for observation. The network writer fills this slot only for transmission.
    password: FixedString<30>,
}

pub(in crate::plugins::games::uo::game) struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: SharedContext) -> anyhow::Result<Vec<HandlerOutput>> {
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
