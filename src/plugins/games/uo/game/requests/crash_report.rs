use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // The report begins with four single-byte version components, followed by the last
        // tile position and facet.
        major: u8,
        minor: u8,
        build: u8,
        revision: u8,
        x: u16,
        y: u16,
        z: i8,
        map: u8,
        // Fixed account, character and textual address slots. Embedded zeros do not shorten
        // the record.
        account: fixed(32),
        character: fixed(32),
        address: fixed(15),
        reserved: u32,
        // Exception code followed by two fixed-size strings and a separate terminator byte.
        exception: u32,
        process: fixed(100),
        report: fixed(100),
        terminator: u8,
        offset: u32
    );
    // Number of 32-bit addresses on the reported call stack. These are local process
    // addresses.
    let count = f.count("count", 1, "frames")?;
    f.list("frames", count, |f| {
        f.u32("address")?;
        Ok(())
    })
}
