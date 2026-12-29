use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // The password field always occupies 30 bytes. Suppress its contents even if the client
    // leaves it blank.
    if f.reading() {
        f.secret("password", 30)?;
    } else {
        if f.has("password") {
            anyhow::ensure!(
                f.value::<String>("password")? == "<redacted>",
                "Expected an empty password slot"
            );
        }
        f.push(&[0; 30])?;
    }
    // Select a slot on this account. The trailing network-order bytes hold the client IPv4
    // address.
    layout!(f, slot: u32, client_ip: ipv4);
    Ok(())
}
