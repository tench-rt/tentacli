use crate::plugins::games::uo::protocol::Fields;

// ServUO.UseReq treats bit 31 as a request for the player paperdoll. With that bit clear the
// value identifies the mobile or item being used.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    f.serial("serial")
}
