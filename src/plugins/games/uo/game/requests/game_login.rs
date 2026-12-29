use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The game server receives the relay key, then two padded 30-byte account fields. Hide
    // both the key and password when displaying the packet.
    layout!(f, key: secret(4), account_name: fixed(30), password: secret(30));
    Ok(())
}
