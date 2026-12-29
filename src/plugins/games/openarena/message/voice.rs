use anyhow::Result;
use serde_json::{Value, json};

use super::{Service, ServiceHandler};
use crate::plugins::games::openarena::decode::Decoder;
use crate::plugins::games::openarena::opcodes::ServerOpcode as Opcode;

pub(super) struct Handler;

impl ServiceHandler for Handler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()> {
        let opcode = service.opcode;
        let start = service.start;
        service.append("voice", |d, _, _| voip(d, opcode, start))
    }
}

fn voip(d: &mut Decoder, op: u8, start: usize) -> Result<Value> {
    let codec = d.field_from("codec", start, |_| {
        Ok(if op == Opcode::SVC_VOIP_SPEEX {
            "SPEEX"
        } else {
            "OPUS"
        })
    })?;
    // Client slot of the speaker. One service can hold several encoded audio frames.
    let sender = d.number("client_id", 16)?;
    // A new talk burst starts a new generation. Sequence numbers order frames within that
    // burst (CL_ParseVoip).
    let generation = d.number("generation", 8)?;
    let sequence = d.number("sequence", 32)?;
    // Frame count and compressed byte length are independent. The byte length bounds the
    // following codec data.
    let frames = d.number("frames", 8)?;
    let size = d.number("size_bytes", 16)?;
    // Bit 0 enables positional playback. Bit 1 requests direct playback to the listener.
    let flags = d.number("flags", 2)?;
    // Read exactly size bytes at this bit offset. Neither voice data nor the next service is
    // padded to a byte boundary.
    let data = d.bytes("data", size as usize)?;
    Ok(json!({
        "codec": codec,
        "client_id": sender,
        "generation": generation,
        "sequence": sequence,
        "frames": frames,
        "size_bytes": size,
        "flags": crate::plugins::games::openarena::labels::mask(flags, &["SPATIAL", "DIRECT"]),
        "data": data,
    }))
}
