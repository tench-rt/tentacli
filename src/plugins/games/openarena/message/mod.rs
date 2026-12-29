mod baseline;
mod configstring;
mod datagram;
mod download;
mod gamestate;
mod no_op;
mod reply;
mod server_command;
mod snapshot;
mod types;
mod voice;

#[cfg(any(feature = "recording", feature = "replay"))]
pub(super) use datagram::normalize;
pub(super) use reply::build as reply;

use anyhow::Result;

use crate::client::prelude::*;
use crate::plugins::games::openarena::opcodes::ServerOpcode as Opcode;
use types::Service;

pub(super) struct ChannelProcessor;

impl Processor for ChannelProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> Result<Vec<Box<dyn PacketHandler>>> {
        // There is no single opcode on a netchan header. The first service
        // follows the Huffman-coded acknowledgement inside the payload.
        Ok(match opcode {
            PacketOpcode::None => vec![Box::new(datagram::Handler)],
            _ => vec![],
        })
    }
}

// A service spans part of a Huffman bit stream. It cannot be passed to
// PacketHandler on its own because it has no byte-aligned body or length.
trait ServiceHandler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()>;
}

fn service_handler(opcode: u8) -> Option<&'static dyn ServiceHandler> {
    Some(match opcode {
        Opcode::SVC_NOP => &no_op::Handler,
        Opcode::SVC_GAMESTATE => &gamestate::Handler,
        Opcode::SVC_SERVER_COMMAND => &server_command::Handler,
        Opcode::SVC_DOWNLOAD => &download::Handler,
        Opcode::SVC_SNAPSHOT => &snapshot::Handler,
        Opcode::SVC_VOIP_SPEEX | Opcode::SVC_VOIP_OPUS => &voice::Handler,
        // CONFIGSTRING and BASELINE are nested inside GAMESTATE. EOF belongs
        // to the current stream and must be consumed by its caller.
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_top_level_service_records_have_stream_handlers() {
        for &opcode in Opcode::ALL {
            let nested_or_end = matches!(
                opcode,
                Opcode::SVC_CONFIGSTRING | Opcode::SVC_BASELINE | Opcode::SVC_EOF
            );
            assert_eq!(
                service_handler(opcode).is_some(),
                !nested_or_end,
                "{:?}",
                Opcode::get_opcode_name(opcode)
            );
        }
    }
}
