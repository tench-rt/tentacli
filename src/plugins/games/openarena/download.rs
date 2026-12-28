use anyhow::Result;
use serde_json::{Value, json};

use super::decode::{Decoder, MAX_STRING_CHARS};
use super::message::{Service, ServiceProcessor};

pub(super) struct DownloadProcessor;

impl ServiceProcessor for DownloadProcessor {
    fn process(&self, service: Service<'_, '_>) -> Result<()> {
        service.append("downloads", |d, _, _| download(d))
    }
}

fn download(d: &mut Decoder) -> Result<Value> {
    // Inspect advertised blocks only. The observer never installs server files.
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
    let len = d.number("size_bytes", 16)?;
    row["size_bytes"] = len.into();
    row["data"] = d.bytes("data", len as usize)?.into();
    Ok(row)
}
