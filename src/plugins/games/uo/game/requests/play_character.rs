use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    // ClassicUO writes 0xEDEDEDED before the name. ServUO skips the marker.
    layout!(
        f,
        marker: u32,
        name: fixed(30),
        reserved: u16,
        // ClassicUO writes the protocol feature mask here. The next 24 bytes are padding before
        // the selected account slot.
        client_flags: client_mask,
        padding: skip(24),
        // The zero-based character slot selects the entry. The final word is the client IPv4
        // address in network order.
        slot: u32,
        client_ip: ipv4
    );
    Ok(())
}
