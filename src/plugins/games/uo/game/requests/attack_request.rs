use crate::plugins::games::uo::protocol::Fields;

// The only serial is the intended target. ServUO.AttackReq obtains the attacking mobile from
// the connection.
pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    f.serial("serial")
}
