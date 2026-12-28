use crate::client::Packet;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, layout};

use super::processors::Decode;

// These messages describe the connection after the login-server relay.
pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::KICK_PLAYER => layout!(serial: u32),
        Opcode::GOD_MODE | Opcode::PAUSE => layout!(enabled: boolean),
        Opcode::KR_ENCRYPTION_RESPONSE => kr_response,
        Opcode::LOGIN_DELAY => login_delay,
        Opcode::VERSION_OK
        | Opcode::CHECK_VERSION
        | Opcode::RESTART_VERSION
        | Opcode::SEQUENCE
        | Opcode::GAME_CENTRAL_MONITOR => protocol::inspect,
        _ => return None,
    }))
}

fn kr_response(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        // The KR negotiation is only inspected. Keep key material out of all views.
        for name in ["first", "second", "third", "fourth"] {
            if name == "fourth" {
                f.u32("reserved")?;
            }
            let length = f.u32(&format!("{name}_length"))?;
            f.secret(name, length as usize)?;
        }
        Ok(())
    })
}

fn login_delay(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        let delay = u16::from(f.u8("delay_steps")?);
        f.derived_from(
            "minimum_seconds",
            "delay_steps",
            delay.saturating_sub(1) * 10,
        );
        f.derived_from("maximum_seconds", "delay_steps", delay * 10);
        Ok(())
    })
}
