use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Client preference for the privileged editing interface. The requested state alone does
    // not establish server permissions.
    layout!(f, enabled: boolean);
    Ok(())
}
