use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::windward::fields::Text;

// GlobalManager.OnNetworkConnect uses the special world-generation
// channel. Other channels correspond to procedural regions or instances.
pub(crate) const MAP: i32 = 10000;

#[derive(BinRead, Serialize, FieldsMetadata)]
pub(super) struct Channel {
    pub channel_id: i32,
    pub population: u16,
    pub limit: u16,
    // Both flags are one-byte .NET booleans. A protected world map uses
    // the game's build marker. Other protected channels are left alone.
    pub protected: u8,
    pub persistent: u8,
    pub level: Text,
    pub info: Text,
}

impl Channel {
    pub fn available(&self) -> bool {
        self.channel_id >= 0
            && self.population < self.limit
            && (self.channel_id == MAP || self.protected == 0)
    }
}

// ZoneData.UpdateChannelInfo encodes towns per faction as one character
// per faction (0..9, then A=10). The war deadline uses TNet server ms.
// Keep the original text so unfamiliar extensions remain inspectable.
pub(crate) fn channel_info(row: &mut Value) {
    let Some(info) = row["info"].as_str().filter(|s| !s.is_empty()) else {
        return;
    };
    let mut parts = info.split('|');
    let counts = parts.next().unwrap_or_default();
    if counts.len() > 8 {
        return;
    }
    let Some(towns) = counts
        .chars()
        .map(|c| c.to_digit(36))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let mut data = json!({"towns_by_faction":towns});
    for field in [
        "war",
        "war_until_ms",
        "terrain_size",
        "challenge_level",
        "region_type",
    ] {
        if let Some(value) = parts.next().and_then(|s| s.parse::<i64>().ok()) {
            data[field] = value.into();
        }
    }
    row["region"] = data;
}
