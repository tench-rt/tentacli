use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // UO Live block checksums share the map-edit packet ID.
    layout!(f, block: u32, reserved: reserved(6), command: u8, map: u8);
    // After the block, command and facet, read successive 16-bit checksums up to the frame
    // boundary. No static art records follow in this direction.
    f.records("checksums", 2, |f| {
        f.u16("checksum")?;
        Ok(())
    })?;
    Ok(())
}
