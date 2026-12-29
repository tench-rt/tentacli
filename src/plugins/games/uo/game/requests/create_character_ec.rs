use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        marker: u32,
        // Enhanced Client creation places the account slot before the fixed name and reserved
        // area.
        slot: u32,
        name: fixed(30),
        reserved: reserved(30),
        profession: u8,
        city: u8,
        // Gender and race are separate bytes here, followed by three starting stats.
        gender: u8,
        race: u8,
        strength: u8,
        dexterity: u8,
        intelligence: u8,
        skin_hue: hue,
        flags: client_mask,
        unknown: u32
    );
    // Four fixed skill ID and value pairs. The 25-byte gap after them is outside the
    // appearance list.
    f.list("skills", 4, |f| {
        layout!(f, id: u8, value: u8);
        Ok(())
    })?;
    f.skip("padding", 25)?;
    // Five bytes per equipped appearance choice. Layer picks a body slot, hue selects a
    // palette and graphic selects the art.
    f.records("appearance", 5, |f| {
        layout!(f, layer: u8, hue: hue, graphic: u16);
        Ok(())
    })
}
