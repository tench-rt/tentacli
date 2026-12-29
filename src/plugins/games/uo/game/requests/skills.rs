use crate::plugins::games::uo::inspection::labels::{LOCKS, SKILLS};
use crate::plugins::games::uo::protocol::Fields;

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The skill field is a zero-based table index. The lock byte selects increase (0),
    // decrease (1) or hold (2).
    if let Some(name) = SKILLS.get(f.u16("skill")? as usize) {
        f.label("skill", name);
    }
    f.named_byte("lock", LOCKS)?;
    Ok(())
}
