use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // Two adjacent 30-byte slots. Keep the password masked even when the account name ends
    // early.
    layout!(f, account_name: fixed(30), password: secret(30));
    // ClassicUO finishes the account request with 0xFF. Leave room for shorter forms and any
    // extra bytes from other clients.
    if f.has("next_login_key") {
        f.u8("next_login_key")?;
    }
    if f.has("extra") {
        f.tail("extra")?;
    }
    Ok(())
}
