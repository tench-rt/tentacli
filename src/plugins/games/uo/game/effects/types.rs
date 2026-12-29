use crate::plugins::games::uo::protocol::{Fields, layout};

// All three effect packets start with the same trajectory and timing fields.
pub(super) fn trajectory(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // 0 = moving, 1 = lightning, 2 = location, 3 = attached effect.
        kind: u8,
        // Start and end object serials. A location effect can set both to zero and rely only
        // on coordinates.
        source: serial,
        target: serial,
        // Artwork for the effect, followed by its start and end tile positions with signed
        // elevation.
        graphic: u16,
        source_x: u16,
        source_y: u16,
        source_z: i8,
        target_x: u16,
        target_y: u16,
        target_z: i8,
        // Animation speed parameter. Duration is a distinct timeout, in 50 ms steps for
        // ClassicUO moving, location and fixed effects. Zero disables that timeout.
        speed: u8,
        duration_ticks: u8,
        reserved: u16,
        // Lock the graphic orientation during travel. The next flag requests a burst on
        // arrival.
        fixed_direction: boolean,
        explode: boolean
    );
    Ok(())
}
