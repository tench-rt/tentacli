use anyhow::ensure;

use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The top two bits distinguish the encoded keyword form. The remaining bits select the
    // speech channel.
    let kind = f.u8("message_type")?;
    if let Some(name) = crate::plugins::games::uo::inspection::labels::speech(kind.into()) {
        f.label("message_type", name);
    }
    // The palette, font and four-byte language tag have the same layout in both speech forms.
    layout!(f, hue: u16, font: font(Opcode::UNICODE_SPEECH), language: fixed(4));
    if kind & 0xC0 == 0 {
        return f.terminated("text", Text::Big);
    }
    // Encoded speech uses a 12-bit count followed by packed 12-bit IDs.
    // The string switches from UTF-16BE to UTF-8 in this variant.
    if f.reading() {
        let start = f.position();
        let data = f.rest();
        ensure!(data.len() >= 2, "Missing speech keyword count");
        let count = (u16::from_be_bytes([data[0], data[1]]) >> 4) as usize;
        let bytes = f.take(((count + 1) * 12).div_ceil(8))?;
        f.derived("keyword_count", count);
        f.bits("keyword_count", start, 0..12);
        if count != 0 {
            f.bits("keywords", start, 12..(count + 1) * 12);
        }
        let mut keywords = Vec::with_capacity(count);
        for i in 1..=count {
            let at = i * 12 / 8;
            // Consecutive IDs straddle byte boundaries. Alternate the high twelve and low
            // twelve bits of the overlapping pairs.
            let pair = u16::from_be_bytes([bytes[at], bytes[at + 1]]);
            f.bits(&format!("keywords/{}", i - 1), start, i * 12..(i + 1) * 12);
            keywords.push(if i % 2 == 0 { pair >> 4 } else { pair & 0x0FFF });
        }
        f.derived("keywords", keywords);
    } else {
        let ids: Vec<u16> = f.value("keywords")?;
        if f.has("keyword_count") {
            ensure!(
                f.value::<usize>("keyword_count")? == ids.len(),
                "Speech keyword count mismatch"
            );
        }
        ensure!(ids.len() < 4096, "Too many speech keywords");
        let mut data = vec![0; ((ids.len() + 1) * 12).div_ceil(8)];
        for (i, id) in std::iter::once(ids.len() as u16).chain(ids).enumerate() {
            ensure!(id < 4096, "Invalid 12-bit keyword");
            let at = i * 12 / 8;
            let pair = if i % 2 == 0 { id << 4 } else { id };
            data[at] |= (pair >> 8) as u8;
            data[at + 1] = pair as u8;
        }
        f.push(&data)?;
    }
    f.terminated("text", Text::Utf8)
}
