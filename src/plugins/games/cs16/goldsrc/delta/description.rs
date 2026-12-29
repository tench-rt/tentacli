use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// World::ParseDeltaDescription bootstraps all tables from the seven
// fields in Delta::m_MetaDescription. Field offsets describe the original
// C structs and never index into Tentacli memory.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    table: Text,
    count: u16,
}

command_handler!(|d, s| {
    use super::types::{Field, mask};
    let header = d.read::<Incoming>()?;
    let name = header.table.string().to_ascii_lowercase();
    ensure!(
        (1..=56).contains(&header.count),
        "Invalid delta field count"
    );
    let mut fields = Vec::new();
    for i in 0..header.count {
        let path = format!("fields/{i}");
        let changed = mask(d, &path, 7)?;
        let mut field = Field::default();
        if changed & 1 != 0 {
            field.flags = d.number(&format!("{path}/flags"), 32)?;
        }
        if changed & 2 != 0 {
            field.name = d.string(&format!("{path}/name"))?;
        }
        if changed & 4 != 0 {
            field.offset = d.number(&format!("{path}/offset"), 16)? as u16;
        }
        if changed & 8 != 0 {
            field.size = d.number(&format!("{path}/size"), 8)? as u8;
        }
        if changed & 16 != 0 {
            field.width = d.number(&format!("{path}/width"), 8)? as usize;
        }
        // Meta-description scales both floating point multipliers by 4000.
        if changed & 32 != 0 {
            field.pre = f64::from(d.number(&format!("{path}/pre"), 32)?) / 4000.0;
        }
        if changed & 64 != 0 {
            field.post = f64::from(d.number(&format!("{path}/post"), 32)?) / 4000.0;
        }
        field.validate()?;
        fields.push(field);
    }
    let out = json!({"table":name, "count":header.count, "fields":fields});
    std::sync::Arc::make_mut(&mut s.descriptions).insert(name, fields);
    Ok(out)
});
