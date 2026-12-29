use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // The serial identifies the open menu. The following short is the separate menu ID.
        serial: u32,
        menu: u16,
        // ServUO.MenuResponse converts the one-based choice to a zero-based list index. Zero
        // cancels the menu.
        index: u16,
        // Icon art and hue associated with the selected entry. The index determines the chosen
        // action.
        graphic: u16,
        hue: hue
    );
    Ok(())
}
