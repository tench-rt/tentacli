use crate::plugins::games::uo::protocol::Fields;

// Serial of the object whose label is requested. The single-click message has no coordinates
// or click count.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    f.serial("serial")
}
