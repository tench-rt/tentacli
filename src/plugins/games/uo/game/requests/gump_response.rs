use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The serial and gump ID choose an open dialog instance. The button ID identifies the
    // activated control.
    f.u32("serial")?;
    let gump = f.u32("gump")?;
    f.u32("button")?;
    if gump == 0x1CD && !f.has("switches") {
        // The virtue menu has a short reply without switches or text entries.
        return Ok(());
    }
    // Only selected checkbox and radio IDs are listed. IDs are four bytes even if the dialog
    // has very few controls.
    let switches = f.count("switch_count", 4, "switches")?;
    f.list("switches", switches, |f| {
        f.u32("id")?;
        Ok(())
    })?;
    // Each text entry starts with a two-byte control ID followed by counted UTF-16 text.
    let entries = f.count("entry_count", 4, "entries")?;
    f.list("entries", entries, |f| {
        layout!(f, id: u16, text: unicode16);
        Ok(())
    })
}
