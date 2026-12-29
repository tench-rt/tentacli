use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::FixedString;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(LOGIN_SEED)]
#[opcode(U8(Opcode::LOGIN_SEED))]
#[bw(big)]
struct LoginSeed {
    // Client IPv4 word used in the initial 0xEF greeting from version 6.0.4.0 onward.
    seed: u32,
    // Major, minor, build and revision. Each part occupies a full big-endian word.
    version: [u32; 4],
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(LOGIN_SEED)]
#[opcode(PacketOpcode::None)]
#[bw(big)]
struct LegacySeed {
    // Older clients send just the four seed bytes without an opcode or version.
    seed: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(ACCOUNT_LOGIN)]
#[opcode(U8(Opcode::ACCOUNT_LOGIN))]
#[bw(big)]
struct Outgoing {
    // Account and password are separate 30-byte padded buffers.
    account_name: FixedString<30>,
    // The packet view contains a placeholder. The writer substitutes private data only in the
    // outgoing buffer.
    password: FixedString<30>,
    // Single trailing login byte. The Classic client convention used here is 0xFF.
    next_login_key: u8,
}

pub struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: Arc<RwLock<CtxMap>>) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = context.read().await;
        let config = Config::get(&ctx)?;
        let seed = u32::from(config.game.my_ip);
        let version = config.game.version;
        let seed = if version >= [6, 0, 4, 0] {
            LoginSeed {
                seed,
                version: version.map(u32::from),
            }
            .pack()?
        } else {
            LegacySeed { seed }.pack()?
        };
        let login = Outgoing {
            account_name: FixedString::new(&config.connection.account_name)?,
            password: FixedString::new("<redacted>")?,
            next_login_key: 0xFF,
        }
        .pack()?;

        Ok(vec![packets(vec![seed, login])])
    }
}
