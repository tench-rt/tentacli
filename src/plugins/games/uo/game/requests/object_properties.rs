use crate::plugins::games::uo::protocol::Fields;

// Request property lists for the supplied four-byte serials. The remaining length gives the
// number of records, with no count word.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    f.records("objects", 4, |f| f.serial("serial"))
}
