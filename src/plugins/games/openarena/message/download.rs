use anyhow::Result;
use serde_json::{Value, json};

use super::{Service, ServiceHandler};
use crate::plugins::games::openarena::decode::{Decoder, MAX_STRING_CHARS};

pub(super) struct Handler;

impl ServiceHandler for Handler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()> {
        service.append("downloads", |d, _, _| download(d))
    }
}

fn download(d: &mut Decoder) -> Result<Value> {
    // Inspect advertised blocks only. The observer never installs server files.
    // File chunk number, starting at zero. Only the first block carries the total file size
    // (CL_ParseDownload).
    let block = d.number("block", 16)?;
    let mut row = json!({"block": block});
    if block == 0 {
        let size = d.number("file_size_bytes", 32)? as i32;
        // A negative size announces an error string instead of block data.
        row["file_size_bytes"] = size.into();
        if size < 0 {
            row["error"] = d.string("error", MAX_STRING_CHARS)?.into();
            return Ok(row);
        }
    }
    // Payload length for this block in bytes. Zero is the end-of-file marker.
    let len = d.number("size_bytes", 16)?;
    row["size_bytes"] = len.into();
    row["data"] = d.bytes("data", len as usize)?.into();
    Ok(row)
}
