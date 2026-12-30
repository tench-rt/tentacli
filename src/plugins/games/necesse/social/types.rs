use super::super::decode::Decoder;
use anyhow::{Result, ensure};

// GameMessage.registry is independent of the network opcodes. Localized
// messages transmit keys and replacement arguments, not rendered UI text.
pub(in super::super) fn message(d: &mut Decoder<'_>) -> Result<()> {
    nested(d, 0)
}

fn nested(d: &mut Decoder<'_>, depth: u8) -> Result<()> {
    // Limit local recursion for nested translations and message builders.
    ensure!(depth < 16, "Excessive Necesse message nesting");
    match d.u16("message_type")? {
        0 => {
            d.string("text")?;
        }
        1 => {
            d.string("category")?;
            d.string("key")?;
            let n = d.u16("count")?;
            d.list("replacements", n.into(), |d, _| {
                d.string("key")?;
                d.content("value", |d| nested(d, depth + 1))
            })?;
        }
        2 => {
            let n = d.u16("count")?;
            d.list("parts", n.into(), |d, _| {
                d.content("value", |d| nested(d, depth + 1))
            })?;
        }
        _ => anyhow::bail!("Unknown Necesse game message kind"),
    }
    Ok(())
}

// ClientRelationshipData may contain a second player's desktop ID.
pub(in super::super) fn relationship(d: &mut Decoder<'_>) -> Result<()> {
    if d.flag("has_relationship")? {
        d.private_id("partner_redacted")?;
        d.flag("player_partner")?;
    }
    Ok(())
}
