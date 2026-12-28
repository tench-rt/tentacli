use anyhow::Result;
use serde_json::{Value, json};

use super::decode::Decoder;
use super::message::{Service, ServiceProcessor};
use super::opcodes::ServerOpcode as Opcode;

pub(super) struct VoiceProcessor;

impl ServiceProcessor for VoiceProcessor {
    fn process(&self, service: Service<'_, '_>) -> Result<()> {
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
    let sender = d.number("client_id", 16)?;
    let generation = d.number("generation", 8)?;
    let sequence = d.number("sequence", 32)?;
    let frames = d.number("frames", 8)?;
    let size = d.number("size_bytes", 16)?;
    // The two flag bits do not align the codec data or the next service.
    let flags = d.number("flags", 2)?;
    let data = d.bytes("data", size as usize)?;
    Ok(json!({
        "codec": codec,
        "client_id": sender,
        "generation": generation,
        "sequence": sequence,
        "frames": frames,
        "size_bytes": size,
        "flags": super::labels::mask(flags, &["SPATIAL", "DIRECT"]),
        "data": data,
    }))
}
