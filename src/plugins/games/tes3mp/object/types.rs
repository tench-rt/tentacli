use super::super::decode::Decoder;
use anyhow::{Result, ensure};
use serde_json::{Value, json};

// ObjectPacket::PacketHeader shares one origin and (except media) one
// cell. Console and container packets insert extra fields before the list.
pub(super) enum Layout {
    Cell,
    Media,
    Console,
    Container,
}

pub(super) fn batch(
    d: &mut Decoder<'_>,
    layout: Layout,
    mut read: impl FnMut(&mut Decoder<'_>) -> Result<Value>,
) -> Result<Value> {
    let origin = d.u8("origin")?;
    let mut value = json!({"origin": origin});
    if matches!(origin, 3 | 4) {
        // Client-side local or global script.
        value["origin_script"] = d.string("origin_script")?.into();
    }
    let count = d.count()?;
    ensure!(count <= 3000, "TES3MP ObjectPacket exceeds maxObjects");
    value["count"] = count.into();
    if !matches!(layout, Layout::Media) {
        value["cell"] = d.cell("cell")?;
    }
    match layout {
        Layout::Console => value["command"] = d.string("command")?.into(),
        Layout::Container => {
            // SET/ADD/REMOVE/REQUEST (0..3), then drag, drop, take all,
            // reply or restock (1..5, zero when unspecified).
            value["action"] = d.u8("action")?.into();
            value["subaction"] = d.u8("subaction")?.into();
        }
        _ => {}
    }
    value["objects"] = json!(d.array("objects", count, |d, _| read(d))?);
    Ok(value)
}

pub(super) fn source(d: &mut Decoder<'_>, key: &str) -> Result<Value> {
    d.field(key, |d| {
        let mut source = d.subject()?;
        if source["player"] == false {
            source["name"] = d.text("name")?.into();
        }
        Ok(source)
    })
}
