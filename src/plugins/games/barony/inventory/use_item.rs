use super::types::ItemRequest;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, ItemRequest::unpack)?;
    Ok(())
}
