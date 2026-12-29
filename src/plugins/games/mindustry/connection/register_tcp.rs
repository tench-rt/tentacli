use anyhow::{Result, ensure};
use async_trait::async_trait;
use tokio::net::UdpSocket;

use super::types::Registration;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::network::Live;
use crate::plugins::games::mindustry::opcodes::Framework;

pub async fn register(socket: &UdpSocket, id: i32) -> Result<()> {
    let mut datagram = Framework::REGISTER_UDP.to_be_bytes().to_vec();
    datagram.extend(id.to_be_bytes());
    ensure!(
        socket.send(&datagram).await? == datagram.len(),
        "Short UDP registration"
    );
    Ok(())
}

// Arc assigns a connection ID on TCP. The first UDP registration repeats it so both
// transports refer to the same observer session.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let id = Registration::unpack(packet)?.connection_id;
        let socket = {
            let mut ctx = context.write().await;
            let Some(live) = ctx.get_mut::<Live>() else {
                return Ok(vec![]);
            };
            ensure!(live.login.is_some(), "Duplicate Mindustry registration");
            live.registration = Some(id);
            live.socket.clone()
        };
        register(&socket, id).await?;
        Ok(vec![])
    }
}
