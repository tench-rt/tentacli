use crate::plugins::games::uo::protocol::Fields;

// Request a display name for this mobile serial. The connection supplies the requesting
// player.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    f.serial("serial")
}
