use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::labels::grid_index;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields, config: &Config) -> anyhow::Result<()> {
    // The held item comes first. X/Y can be coordinates inside a container or absolute land
    // tiles, depending on the destination serial.
    layout!(f, serial: serial, x: u16, y: u16, z: i8);
    // ServUO.DropReq6017 reads an extra grid slot after Z. Older DropReq reads the
    // destination serial immediately.
    if config.game.version >= [6, 0, 1, 7] {
        let index = f.u8("grid_index")?;
        f.annotation("grid_index_description", "grid_index", grid_index(index));
    }
    // The destination can be a mobile or a container. 0xFFFFFFFF requests a drop on the
    // ground.
    f.u32("container")?;
    Ok(())
}
