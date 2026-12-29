use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // The middle version component is a word, surrounded by two single-byte components.
        major: u8,
        minor: u16,
        build: u8,
        // Four fixed-length hardware and OS descriptions. An early null leaves padding until
        // the next 32-byte boundary.
        operating_system: fixed(32),
        processor: fixed(32),
        graphics: fixed(32),
        audio: fixed(32),
        // Screen dimensions in pixels precede the reported memory and disk values. Both
        // capacities use 32-bit fields.
        screen_width: u16,
        screen_height: u16,
        memory: u32,
        disk: u32,
        reserved: u32
    );
    Ok(())
}
