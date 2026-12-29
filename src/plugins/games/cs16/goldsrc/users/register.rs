use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// SV_SendUserReg sends a fixed, zero-padded 16-byte name. Size 255
// means each occurrence is preceded by its own unsigned byte length.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    message_id: u8,
    size: u8,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    ensure!(
        msg.message_id >= 64,
        "DLL message overlaps an engine service"
    );
    // Display the padded string as a single field with all 16 bytes.
    let padded = d.raw("name", 16)?;
    let bytes = padded.split(|b| *b == 0).next().unwrap_or_default();
    let name = String::from_utf8_lossy(bytes).into_owned();
    ensure!(
        !name.is_empty() && !name.contains(['/', '~']),
        "Invalid user message name"
    );
    let reg = super::super::state::Registration {
        name: name.clone(),
        size: msg.size,
    };
    std::sync::Arc::make_mut(&mut s.registered).insert(msg.message_id, reg);
    Ok(json!({"message_id":msg.message_id,"size":msg.size,"name":name}))
});
