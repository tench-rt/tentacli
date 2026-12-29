use anyhow::Result;

use crate::plugins::games::uo::inspection::spells;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The subcommand chooses how to read the remaining input. Most actions carry text, but
    // spellbook and door requests can carry a single byte.
    let command = f.u8("command")?;
    let name = match command {
        0x00 => "GO",
        0x24 => "USE_SKILL",
        0x27 => "CAST_FROM_BOOK",
        0x2F => "USE_SCROLL",
        0x43 => "OPEN_SPELLBOOK",
        0x56 => "CAST_SPELL",
        0x58 => "OPEN_DOOR",
        0xC7 => "ANIMATE",
        0xF4 => "INVOKE_VIRTUE",
        _ => "UNKNOWN",
    };
    f.label("command", name);
    match command {
        0x43 if f.has("book") => layout!(f, book: u8),
        0x58 if f.has("reserved") => layout!(f, reserved: u8),
        0x43 | 0x58 => {}
        0x27 | 0x2F | 0x56 => spell_arguments(f, command)?,
        _ => f.remainder_text("arguments", Text::Utf8)?,
    }
    Ok(())
}

// 0x12 carries decimal text. ServUO reads a spell ID and optional book
// serial for 0x27, but the first argument of 0x2F is a scroll serial.
fn spell_arguments(f: &mut Fields, command: u8) -> Result<()> {
    let start = f.position();
    let input = f.rest();
    f.remainder_text("arguments", Text::Utf8)?;
    if !f.reading() {
        for key in ["spell", "spell_name", "spellbook", "item", "target"] {
            f.annotation(key, "arguments", "");
        }
        return Ok(());
    }

    let Ok(text) = std::str::from_utf8(input) else {
        return Ok(());
    };
    let text = text.trim_end_matches('\0');
    let mut rest = text;
    // Preserve the exact byte span of each decimal argument so selecting a derived ID
    // highlights only its digits.
    let mut number = |key: &str| {
        rest = rest.trim_ascii_start();
        let offset = text.len() - rest.len();
        let part = rest.split_ascii_whitespace().next()?;
        rest = &rest[part.len()..];
        let value = part.parse::<u32>().ok()?;
        f.derived(key, value);
        f.span(key, start + offset, part.len());
        Some(value)
    };
    if command == 0x2F {
        number("item");
        // A ground-targeted scroll has x, y, z instead of a target serial.
        if text.split_ascii_whitespace().count() == 2 {
            number("target");
        }
    } else {
        let id = number("spell");
        if command == 0x27 {
            number("spellbook");
        }
        if let Some(name) = id.and_then(|id| id.try_into().ok()).and_then(spells::name) {
            f.label("spell", name);
        }
    }
    Ok(())
}
