use binrw::BinWrite;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;

// Local throttle for automatic name and property lookups, independent of PING.
const QUERY_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PING)]
#[opcode(U8(Opcode::PING))]
#[bw(big)]
struct Outgoing {
    sequence: u8,
}

pub(super) fn start(
    interval: u64,
    packet_tx: Sender<Vec<Packet>>,
    broadcast_tx: async_broadcast::Sender<OrderedOutput>,
    cancel: CancellationToken,
    context: Arc<RwLock<CtxMap>>,
) {
    tokio::spawn(async move {
        let run = async {
            let mut sequence = 0u8;
            let delay = Duration::from_secs(interval);
            let mut next_ping = tokio::time::Instant::now() + delay;

            loop {
                let packet = tokio::select! {
                    _ = tokio::time::sleep_until(next_ping), if interval > 0 => {
                        next_ping = tokio::time::Instant::now() + delay;

                        if context.read().await.get::<super::InWorld>().is_none() {
                            continue;
                        }

                        let Ok(ping) = (Outgoing { sequence }).pack() else {
                            break;
                        };

                        sequence = sequence.wrapping_add(1);
                        ping
                    }
                    _ = tokio::time::sleep(QUERY_INTERVAL) => {
                        let mut ctx = context.write().await;

                        if ctx.get::<super::InWorld>().is_none() {
                            continue;
                        }

                        let Ok(config) = Config::shared(&ctx).cloned() else {
                            break;
                        };
                        let Some(inspector) = ctx.get_mut::<Inspector>() else {
                            break;
                        };
                        let Ok(Some(packet)) = inspector.next_query(&config) else {
                            continue;
                        };

                        packet
                    }
                };

                let output = packets(vec![packet]);
                if let HandlerOutput::Packets(batch) = &output
                    && packet_tx.send(batch.clone()).await.is_err()
                {
                    break;
                }

                let event = OrderedOutput::new(super::PLUGIN_LABEL, Arc::new(vec![output]));
                let _ = broadcast_tx.broadcast(event).await;
            }
        };

        cancel.run_until_cancelled(run).await;
    });
}
