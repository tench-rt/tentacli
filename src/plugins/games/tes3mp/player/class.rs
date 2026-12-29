use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use super::super::decode::handler;
use crate::client::prelude::*;

#[derive(BinRead, Serialize, FieldsMetadata)]
struct ClassData {
    attributes: [i32; 2],
    // ESM::Class::CLDTstruct. 0 combat, 1 magic, 2 stealth.
    specialization: i32,
    skills: [[i32; 2]; 5], // Each pair holds one minor and one major skill.
    playable: i32,
    calc: i32,
}

handler!(|d| {
    let id = d.text("class_id")?;
    let mut value = json!({"class_id": id});
    if id.is_empty() {
        // Custom class
        value["name"] = d.string("name")?.into();
        value["description"] = d.string("description")?.into();
        value["class_data"] = json!(d.record::<ClassData, 60>("class_data", true)?);
    }
    Ok(value)
});
