use super::{Fields, Opcode, Text};
use anyhow::{Result, ensure};

pub(super) fn prompt(f: &mut Fields, opcode: u8) -> Result<()> {
    layout!(f, serial: u32, prompt: u32);
    if !f.has("response") {
        return Ok(());
    }
    f.u32("response")?;
    if opcode == Opcode::UNICODE_PROMPT {
        layout!(f, language: fixed(4), text: remainder_text(Text::Little));
    } else {
        f.remainder_text("text", Text::Utf8)?;
    }
    Ok(())
}

pub(super) fn profile(f: &mut Fields, outgoing: bool) -> Result<()> {
    if outgoing {
        let mode = f.u8("mode")?;
        f.u32("serial")?;
        if mode == 1 {
            layout!(f, command: u16, text: unicode16);
        }
    } else {
        layout!(
            f,
            serial: u32,
            header: terminated(Text::Utf8),
            footer: terminated(Text::Big),
            body: terminated(Text::Big)
        );
    }
    Ok(())
}

pub(in super::super) fn affix(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        serial: u32,
        graphic: u16,
        message_type: u8,
        hue: u16,
        font: u16,
        localized_text_id: u32,
        flags: u8,
        name: fixed(30),
        affix: terminated(Text::Utf8),
        arguments: remainder_text(Text::Big)
    );
    Ok(())
}

pub(super) fn bulletin(f: &mut Fields, outgoing: bool) -> Result<()> {
    let command = f.u8("command")?;
    f.u32("board")?;
    match command {
        0 => f.remainder_text("name", Text::Utf8)?,
        1 => layout!(f, serial: u32, parent: u32, poster: text8, subject: text8, date: text8),
        2 => {
            layout!(
                f,
                serial: u32,
                poster: text8,
                subject: text8,
                date: text8,
                body: u16,
                hue: u16
            );
            let count = f.u8("equipment_count")?;
            f.list("equipment", count.into(), |f| {
                layout!(f, graphic: u16, hue: u16);
                Ok(())
            })?;
            bulletin_lines(f, false)?;
        }
        3 | 4 | 6 => layout!(f, serial: u32),
        5 => {
            f.u32("parent")?;
            f.sized_text("subject", Text::Utf8, true, true)?;
            bulletin_lines(f, outgoing)?;
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

fn bulletin_lines(f: &mut Fields, terminated: bool) -> Result<()> {
    let count = f.count("line_count", 1, "lines")?;
    f.list("lines", count, |f| {
        f.sized_text("text", Text::Utf8, true, terminated)
    })
}

pub(in super::super) fn chat(f: &mut Fields) -> Result<()> {
    let command = f.u16("command")?;
    if !f.has("language") {
        return Ok(());
    }
    f.fixed("language", 4)?;
    if !f.has("text") {
        return Ok(());
    }
    match command {
        0x03E8..=0x03E9 | 0x03F1 | 0x03F4 => {
            f.terminated("channel", Text::Big)?;
            if f.has("password_required") {
                f.bool_field("password_required", 2)?;
            }
        }
        0x03ED..=0x03EF | 0x25..=0x27 => {
            if matches!(command, 0x03EE | 0x25..=0x27) {
                f.u16("role")?;
            }
            f.terminated("username", Text::Big)?;
        }
        _ => f.terminated("text", Text::Big)?,
    }
    if f.has("message") {
        f.remainder_text("message", Text::Big)?;
    }
    Ok(())
}

pub(super) fn speech(f: &mut Fields) -> Result<()> {
    let kind = f.u8("message_type")?;
    if let Some(name) = crate::plugins::games::uo::inspection::labels::speech(kind.into()) {
        f.label("message_type", name);
    }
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

pub(in super::super) fn transfer(f: &mut Fields) -> Result<()> {
    layout!(f, marker: u32, transfer_id: u32, reserved: u32, flags: mask(4, &[]));
    f.until_zero("items", 0, |f| {
        layout!(f, serial: u32, length: u32, localized_text_id: u32, text: text8, delimiter: u16);
        Ok(())
    })
}
