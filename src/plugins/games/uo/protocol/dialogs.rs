use anyhow::{Result, ensure};
use flate2::{Decompress, FlushDecompress, Status};
use serde_json::json;

use super::{Fields, Opcode, Text};
use crate::plugins::games::uo::inspection::masks;

pub(in super::super) fn menu(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, menu: u16, question: text8);
    let count = f.u8("count")?;
    f.list("entries", count.into(), |f| {
        layout!(f, graphic: u16, hue: u16, text: text8);
        Ok(())
    })
}

pub(super) fn book(f: &mut Fields, opcode: u8) -> Result<()> {
    f.u32("serial")?;
    if opcode == Opcode::OPEN_BOOK {
        layout!(
            f,
            writable: boolean,
            reserved: u8,
            pages: u16,
            title: fixed(60),
            author: fixed(30)
        );
    } else {
        layout!(
            f,
            legacy_writable: boolean,
            writable: boolean,
            pages: u16,
            title: text16,
            author: text16
        );
    }
    Ok(())
}

pub(super) fn book_pages(f: &mut Fields) -> Result<()> {
    f.u32("serial")?;
    let count = f.count("page_count", 2, "pages")?;
    f.list("pages", count, |f| {
        f.u16("page")?;
        // A client requests the contents of a page with the sentinel 0xFFFF.
        let lines = if !f.reading() && !f.has("lines") {
            f.u16("line_count")? as usize
        } else {
            f.count("line_count", 2, "lines")?
        };
        if lines != 0xFFFF {
            f.list("lines", lines, |f| f.terminated("text", Text::Utf8))?;
        }
        Ok(())
    })?;
    if f.has("terminator") {
        ensure!(f.u8("terminator")? == 0, "Invalid book terminator");
    }
    Ok(())
}

pub(super) fn gump_reply(f: &mut Fields) -> Result<()> {
    f.u32("serial")?;
    let gump = f.u32("gump")?;
    f.u32("button")?;
    if gump == 0x1CD && !f.has("switches") {
        // The virtue menu has a short reply without switches or text entries.
        return Ok(());
    }
    let switches = f.count("switch_count", 4, "switches")?;
    f.list("switches", switches, |f| {
        f.u32("id")?;
        Ok(())
    })?;
    let entries = f.count("entry_count", 4, "entries")?;
    f.list("entries", entries, |f| {
        layout!(f, id: u16, text: unicode16);
        Ok(())
    })
}

fn inflate(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    // Compressed gumps declare a 32-bit size in a 16-bit packet. Bound both
    // the declared size and the decoder's output before allocating.
    ensure!(expected <= 4 * 1024 * 1024, "UO block exceeds 4 MiB");
    let mut result = vec![0; expected + 1];
    let mut zlib = Decompress::new(true);
    let status = zlib.decompress(data, &mut result, FlushDecompress::Finish)?;
    ensure!(
        status == Status::StreamEnd
            && zlib.total_out() == expected as u64
            && zlib.total_in() == data.len() as u64,
        "Invalid UO zlib block"
    );
    result.truncate(expected);
    Ok(result)
}

fn gump_block(f: &mut Fields, name: &str) -> Result<Vec<u8>> {
    let len = f.u32(&format!("{name}_compressed_length"))? as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    ensure!(len >= 4, "Invalid compressed gump length");
    let size = f.u32(&format!("{name}_length"))? as usize;
    f.expand(len - 4, |block| inflate(block, size))
}

pub(in super::super) fn gump(f: &mut Fields, opcode: u8) -> Result<()> {
    layout!(f, serial: u32, gump: u32, x: i32, y: i32);
    if opcode == Opcode::DISPLAY_GUMP {
        f.text16("layout")?;
        let count = f.u16("line_count")?;
        return f.list("lines", count.into(), |f| f.unicode16("text"));
    }

    let layout = gump_block(f, "layout")?;
    f.record(
        "layout",
        f.position() - layout.len(),
        Text::Utf8.decode(&layout)?,
    );
    let count = f.u32("line_count")? as usize;
    let bytes = gump_block(f, "text")?;
    let start = f.position() - bytes.len();
    ensure!(
        count <= bytes.len() / 2 && count <= u16::MAX as usize,
        "Invalid gump line count"
    );
    let mut lines = Fields::reader(&bytes);
    let mut values = Vec::new();
    for i in 0..count {
        let size = u16::from_be_bytes(lines.take(2)?.try_into()?) as usize;
        f.span(&format!("lines/{i}"), start + lines.position(), size * 2);
        values.push(Text::Big.decode(lines.take(size * 2)?)?);
    }
    ensure!(lines.rest().is_empty(), "Trailing gump text");
    f.record("lines", start, values);
    Ok(())
}

pub(in super::super) fn house(f: &mut Fields) -> Result<()> {
    let compression = f.u8("compression")?;
    layout!(f, response: boolean, serial: u32, revision: u32);
    let tiles = f.u16("tile_count")?;
    let length = usize::from(f.u16("buffer_length")?);
    ensure!(length == f.rest().len(), "Invalid house buffer length");
    if compression == 0 {
        return f.list("tiles", tiles.into(), |f| {
            layout!(f, graphic: u16, x: i8, y: i8, z: i8);
            Ok(())
        });
    }
    ensure!(
        compression == 3,
        "Unsupported house compression {compression}"
    );
    let count = f.u8("plane_count")?;
    f.list("planes", count.into(), |f| {
        let plane_start = f.position();
        let plane = f.u8("plane")?;
        let low_size = f.u8("size_low")? as usize;
        let low_length = f.u8("compressed_low")? as usize;
        let high = f.u8("high_bits")? as usize;
        let size = low_size | ((high & 0xF0) << 4);
        let length = low_length | ((high & 0x0F) << 8);
        let mode = plane >> 4;
        f.derived("mode", mode);
        f.bits("mode", plane_start, 0..4);
        f.derived("level", plane & 0x0F);
        f.bits("level", plane_start, 4..8);
        let start = f.position();
        let data = f.expand(length, |block| inflate(block, size))?;
        let width = match mode {
            0 => 5, 1 => 4, 2 => 2,
            _ => anyhow::bail!("Invalid UO house plane mode"),
        };
        ensure!(size.is_multiple_of(width), "Partial house tile");
        let tiles: Vec<_> = data.chunks_exact(width).enumerate().map(|(i, row)| {
            let key = format!("tiles/{i}");
            let offset = start + i * width;
            f.span(&key, offset, width);
            if mode != 2 {
                f.span(&format!("{key}/graphic"), offset, 2);
                for (j, axis) in ["x", "y", "z"].iter().take(width - 2).enumerate() {
                    f.span(&format!("{key}/{axis}"), offset + 2 + j, 1);
                }
            }
            let graphic = u16::from_be_bytes([row[0], row[1]]);
            match mode {
                0 => json!({"graphic": graphic, "x": row[2] as i8, "y": row[3] as i8, "z": row[4] as i8}),
                1 => json!({"graphic": graphic, "x": row[2] as i8, "y": row[3] as i8}),
                _ => json!(graphic),
            }
        }).collect();
        f.record("tiles", start, tiles);
        Ok(())
    })
}

fn mahjong_tile(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        number: u8,
        value: u8,
        y: i16,
        x: i16,
        level: u8,
        direction: u8,
        flags: mask(1, &[(0x10, "FLIPPED")])
    );
    Ok(())
}

pub(super) fn mahjong(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, reserved: u8);
    let command = f.u8("command")?;
    f.label(
        "command",
        match command {
            0x02 => "PLAYERS",
            0x03 => "TILE",
            0x04 => "TILES",
            0x05 => "STATE",
            0x06 => "EXIT_GAME",
            0x0A => "GIVE_POINTS",
            0x0B => "ROLL_DICE",
            0x0C => "BUILD_WALLS",
            0x0D => "RESET_SCORES",
            0x0F => "ASSIGN_DEALER",
            0x10 => "OPEN_SEAT",
            0x11 => "CHANGE_OPTION",
            0x15 => "MOVE_WALL",
            0x16 => "PUBLIC_HAND",
            0x17 => "MOVE_TILE",
            0x18 => "MOVE_DEALER",
            0x19 => "JOIN_GAME",
            0x1A => "RELIEVE",
            _ => "UNKNOWN",
        },
    );
    match command {
        0x02 => {
            layout!(f, flags: u8);
            let seats = f.count("seat_count", 1, "seats")?;
            f.list("seats", seats, |f| {
                layout!(
                    f,
                    serial: u32,
                    dealer: u8,
                    seat: u8,
                    score: i32,
                    reserved: reserved(3),
                    public: boolean,
                    name: fixed(30),
                    absent: boolean
                );
                Ok(())
            })?;
        }
        0x03 => mahjong_tile(f)?,
        0x04 => {
            let count = f.count("tile_count", 2, "tiles")?;
            f.list("tiles", count, mahjong_tile)?;
        }
        0x05 => {
            layout!(
                f,
                reserved2: reserved(3),
                options: mask(1, masks::MAHJONG_OPTIONS),
                die1: u8,
                die2: u8,
                wind: u8,
                dealer_y: i16,
                dealer_x: i16,
                direction: u8,
                wall_y: i16,
                wall_x: i16
            )
        }
        0x06 | 0x0B..=0x0D | 0x19 | 0x1A => {}
        0x0A => layout!(f, seat: u8, points: i32),
        0x0F | 0x10 => layout!(f, seat: u8),
        0x11 => layout!(f, reserved2: reserved(3), options: mask(1, masks::MAHJONG_OPTIONS)),
        0x15 => layout!(f, y: i16, x: i16),
        0x16 => layout!(f, reserved2: reserved(3), public: boolean),
        0x17 => layout!(
            f,
            tile: u8,
            old_direction: u8,
            direction: u8,
            unknown: u8,
            flip: boolean,
            old_y: i16,
            old_x: i16,
            old_level: u8,
            y: i16,
            x: i16,
            level: u8
        ),
        0x18 => layout!(f, direction: u8, wind: u8, y: i16, x: i16),
        _ => f.tail("data")?,
    }
    Ok(())
}
