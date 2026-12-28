use super::{Fields, Opcode, Text};
use anyhow::{Result, ensure};

pub(super) fn trade(f: &mut Fields) -> Result<()> {
    let action = f.u8("action")?;
    f.u32("serial")?;
    match action {
        0 => {
            layout!(f, local_container: u32, remote_container: u32);
            if f.boolean("has_name")? != 0 {
                f.remainder_text("name", Text::Utf8)?;
            }
        }
        1 => {}
        2 => {
            f.bool_field("accepted", 4)?;
            if f.has("remote_accepted") {
                f.bool_field("remote_accepted", 4)?;
            }
            if f.has("reserved") {
                f.u8("reserved")?;
            }
        }
        3 | 4 => {
            layout!(f, gold: u32, platinum: u32);
            if f.has("reserved") {
                f.u8("reserved")?;
            }
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

pub(in super::super) fn vendor(f: &mut Fields, opcode: u8) -> Result<()> {
    f.u32("vendor")?;
    match opcode {
        Opcode::BUY_LIST => {
            let count = f.count("count", 1, "items")?;
            f.list("items", count, |f| {
                layout!(f, price: u32, description: text8);
                Ok(())
            })?;
        }
        Opcode::SELL_LIST => {
            let count = f.count("count", 2, "items")?;
            f.list("items", count, |f| {
                layout!(
                    f,
                    serial: u32,
                    graphic: u16,
                    hue: u16,
                    amount: u16,
                    price: u16,
                    name: text16
                );
                Ok(())
            })?;
        }
        Opcode::SELL_REPLY => {
            let count = f.count("count", 2, "items")?;
            f.list("items", count, |f| {
                layout!(f, serial: u32, amount: u16);
                Ok(())
            })?;
        }
        Opcode::VENDOR_BUY => {
            f.u8("flags")?;
            f.records("items", 7, |f| {
                layout!(f, layer: u8, serial: u32, amount: u16);
                Ok(())
            })?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub(in super::super) fn world_item(f: &mut Fields) -> Result<()> {
    // The high bits in the old object format indicate optional fields.
    let serial = f.u32("serial_flags")?;
    f.derived("serial", serial & 0x7FFF_FFFF);
    f.bits("serial", f.position() - 4, 1..32);
    let start = f.position();
    let graphic = f.u16("graphic_flags")?;
    let offset = if graphic & 0x8000 != 0 {
        f.u8("graphic_offset")?
    } else {
        0
    };
    f.record("graphic", start, (graphic & 0x7FFF) + u16::from(offset));
    f.bits("graphic", start, 1..(f.position() - start) * 8);
    if serial & 0x8000_0000 != 0 {
        f.u16("amount")?;
    }
    let x = f.u16("x_flags")?;
    let y = f.u16("y_flags")?;
    f.derived("x", x & 0x7FFF);
    f.bits("x", f.position() - 4, 1..16);
    f.derived("y", y & 0x3FFF);
    f.bits("y", f.position() - 2, 2..16);
    if x & 0x8000 != 0 {
        f.u8("light")?;
    }
    f.i8("z")?;
    if y & 0x8000 != 0 {
        f.u16("hue")?;
    }
    if y & 0x4000 != 0 {
        f.u8("flags")?;
    }
    Ok(())
}

pub(in super::super) fn packet_list(f: &mut Fields, version: [u8; 4]) -> Result<()> {
    let count = f.u16("count")?;
    f.list("items", count.into(), |f| {
        ensure!(
            f.u8("opcode")? == Opcode::WORLD_ITEM_SA,
            "Expected 0xF3 in packet list"
        );
        layout!(
            f,
            count: u16,
            object_type: u8,
            serial: u32,
            graphic: u16,
            graphic_offset: u8,
            amount: u16,
            amount_copy: u16,
            x: u16,
            y: u16,
            z: i8,
            light: u8,
            hue: u16,
            flags: u8
        );
        if version >= [7, 0, 9, 0] {
            f.u16("reserved")?;
        }
        Ok(())
    })
}

pub(in super::super) fn properties(f: &mut Fields) -> Result<()> {
    layout!(f, property_list_marker: u16, serial: u32, reserved: u16, properties_hash: u32);
    // ServUO ends 0xD6 with a zero 32-bit cliloc ID and no argument length.
    f.until_zero("properties", 4, |f| {
        f.u32("localized_text_id")?;
        let length = f.u16("arguments_bytes")?;
        f.text("arguments", length.into(), Text::Little)
    })
}

pub(in super::super) fn mobile(f: &mut Fields, opcode: u8, version: [u8; 4]) -> Result<()> {
    if opcode == Opcode::MOBILE_MOVING_NEW {
        layout!(
            f,
            serial: u32,
            body: u16,
            body_offset: i8,
            hue: u16,
            flags: u8,
            x: u16,
            y: u16,
            reserved: u16,
            direction: u8,
            z: i8,
            extra: bytes(6)
        );
        return Ok(());
    }
    layout!(
        f,
        serial: u32,
        body: u16,
        x: u16,
        y: u16,
        z: i8,
        direction: u8,
        hue: u16,
        flags: u8,
        notoriety: u8
    );
    if opcode != Opcode::MOBILE_INCOMING {
        f.bytes("extra", 6)?;
    }
    f.until_zero("equipment", 4, |f| {
        f.u32("serial")?;
        let start = f.position();
        let graphic = f.u16("graphic")?;
        f.u8("layer")?;
        if version >= [7, 0, 33, 1] || graphic & 0x8000 != 0 {
            f.u16("hue")?;
        }
        if version < [7, 0, 33, 1] {
            // Older clients use the high bit for the optional hue.
            f.derived("graphic", graphic & 0x7FFF);
            f.bits("graphic", start, 1..16);
        }
        Ok(())
    })
}

pub(in super::super) fn boat(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, speed: u8, direction: u8, facing: u8, x: u16, y: u16, z: i16);
    let count = f.u16("count")?;
    f.list("entities", count.into(), |f| {
        layout!(f, serial: u32, x: u16, y: u16, z: i16);
        Ok(())
    })
}
