//! Offline playback. Use the same packet processors and context callbacks as
//! a live session, without opening transports or issuing generated requests.

#[cfg(feature = "wow-wotlk")]
mod parser;
mod source;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use async_broadcast::{Receiver, Sender as Broadcast};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc::{self, Sender};
use tokio::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use crate::client::{SharedContext, prelude::*};
use crate::plugins::utils::session;
use source::Batch;
pub use source::{Config, ReplayCfg};

#[derive(Default)]
pub struct Input {
    pub path: Option<PathBuf>,
    pub realtime: Option<bool>,
}

/// Original timestamp in milliseconds, available before packet handlers run.
pub(crate) struct ReplayTime(pub i64);

#[derive(Default)]
pub struct Replay;

impl CorePlugin for Replay {
    fn get_tasks(
        &self,
        broadcast_rx: Receiver<OrderedOutput>,
        _: Arc<HashMap<ServerLabel, Sender<Echo>>>,
        shutdown: CancellationToken,
        context: SharedContext,
    ) -> Result<Vec<Task>> {
        let tx = broadcast_rx.new_sender();
        Ok(vec![tokio::spawn(async move {
            let input = context.write().await.remove::<Input>().unwrap_or_default();
            let result = tokio::select! {
                biased;
                _ = shutdown.cancelled() => return Ok(()),
                result = play(input, tx.clone(), context) => result,
            };
            if !cfg!(feature = "tui") {
                // Let headless consumers drain the last batch before exiting.
                while !tx.is_empty() && !shutdown.is_cancelled() {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                shutdown.cancel();
            }
            result
        })])
    }
}

async fn play(input: Input, tx: Broadcast<OrderedOutput>, context: SharedContext) -> Result<()> {
    let source = ReplayCfg::load(input)?;
    let mut player = Player::new(source.realtime, tx, context);
    // Disk reads and Zstd run on a blocking thread. Only two future blocks
    // can be queued, even if a realtime replay waits for a long silent gap.
    let (sender, mut receiver) = mpsc::channel(2);
    let worker = tokio::task::spawn_blocking(move || source.read(sender));
    while let Some(batch) = receiver.recv().await {
        match batch {
            Batch::Recovered => {
                player
                    .notice("Recovered complete blocks from an unfinished session")
                    .await?
            }
            Batch::Ten(start, block) => {
                for row in block.records() {
                    let time = start
                        .checked_add(row.elapsed_ms)
                        .context("TEN timestamp overflow")?;
                    player.record(i64::try_from(time)?, row).await?;
                }
            }
            #[cfg(feature = "wow-wotlk")]
            Batch::Legacy(batch) => {
                for row in batch {
                    player.legacy(row).await?;
                }
            }
        }
    }
    worker.await??;
    // Keep the last packet selected when the file ends.
    Ok(())
}

struct Stream {
    profile: SessionProfile,
    network: Arc<dyn NetworkPlugin>,
    processors: Vec<Box<dyn Processor>>,
}

struct Player {
    context: SharedContext,
    tx: Broadcast<OrderedOutput>,
    streams: HashMap<u16, Stream>,
    realtime: bool,
    first: Option<(i64, Instant)>,
    timestamp: i64,
}

impl Player {
    fn new(realtime: bool, tx: Broadcast<OrderedOutput>, context: SharedContext) -> Self {
        Self {
            context,
            tx,
            streams: HashMap::new(),
            realtime,
            first: None,
            timestamp: 0,
        }
    }

    async fn publish(&self, label: ServerLabel, outputs: Vec<HandlerOutput>) -> Result<()> {
        let mut output = OrderedOutput::new(label, Arc::new(outputs));
        output.timestamp_ms = self.timestamp;
        #[cfg(feature = "tui")]
        let output = output.capture_objects(&self.context).await;
        self.tx
            .broadcast(output)
            .await
            .map_err(|_| anyhow::anyhow!("Replay receiver closed"))?;
        Ok(())
    }

    async fn notice(&self, text: &str) -> Result<()> {
        self.publish(
            "replay",
            vec![HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Info,
                text: text.into(),
            }])],
        )
        .await
    }

    async fn wait_until(&mut self, ms: i64) -> Result<()> {
        self.timestamp = ms;
        if self.realtime {
            let (base, start) = *self.first.get_or_insert_with(|| (ms, Instant::now()));
            // Absolute deadlines avoid adding decode/render time to every delay.
            let delay = Duration::from_millis(ms.saturating_sub(base).max(0) as u64);
            let deadline = start
                .checked_add(delay)
                .context("Invalid replay duration")?;
            if deadline > Instant::now() {
                tokio::time::sleep_until(deadline).await;
            }
        }
        Ok(())
    }

    async fn begin(&mut self, id: u16, label: &str, info: &[u8]) -> Result<()> {
        ensure!(
            !self.streams.contains_key(&id)
                && !self.streams.values().any(|s| s.network.label() == label),
            "Duplicate active TEN stream {id}"
        );
        let (network, profile) = session::networks()
            .find(|(network, _)| network.label() == label)
            .with_context(|| format!("Enable the game plugin for TEN stream {label:?}"))?;
        let label = network.label();
        let mut processors = network.get_processors();
        {
            let mut ctx = self.context.write().await;
            for processor in &mut processors {
                processor.init(&mut ctx)?;
            }
            (profile.restore)(info, &mut ctx)?;
        }
        self.streams.insert(
            id,
            Stream {
                profile,
                network,
                processors,
            },
        );
        self.publish(label, vec![HandlerOutput::Connected]).await
    }

    async fn record(&mut self, ms: i64, row: session::ten::Record<'_>) -> Result<()> {
        self.wait_until(ms).await?;
        let id = row.stream;
        match row.tag {
            session::BEGIN => {
                let len = row
                    .data
                    .iter()
                    .position(|b| *b == 0)
                    .context("Invalid TEN stream header")?;
                let label = std::str::from_utf8(&row.data[..len])?;
                self.begin(id, label, &row.data[len + 1..]).await
            }
            session::END => {
                ensure!(row.data.is_empty(), "Unexpected TEN end data");
                let stream = self.streams.remove(&id).context("Unknown TEN stream end")?;
                let label = stream.network.label();
                let reason = DisconnectReason::Requested;
                {
                    let mut ctx = self.context.write().await;
                    #[cfg(feature = "tui")]
                    ctx.insert(ReplayTime(ms));
                    stream.network.on_disconnect(&reason, &mut ctx);
                    notify_observer(label, &ctx);
                }
                self.publish(
                    label,
                    vec![HandlerOutput::Disconnected {
                        reason,
                        retry: None,
                    }],
                )
                .await
            }
            session::INCOMING => self.packet(id, session::decode_incoming(row.data)?).await,
            session::OUTGOING => self.packet(id, session::decode_outgoing(row.data)?).await,
            _ => anyhow::bail!("Unknown TEN session tag {}", row.tag),
        }
    }

    async fn packet(&mut self, id: u16, mut packet: Packet) -> Result<()> {
        let stream = self
            .streams
            .get_mut(&id)
            .context("Packet outside TEN stream")?;
        let label = stream.network.label();
        ensure!(
            (stream.profile.allowed)(&packet),
            "Unexpected private packet in {label} recording"
        );
        let mut visible = Vec::new();
        // Fast replay must keep the original spacing for time-dependent processors.
        self.context
            .write()
            .await
            .insert(ReplayTime(self.timestamp));
        if packet.metadata.packet_type == PacketType::Incoming {
            for processor in &mut stream.processors {
                let outputs = match processor.process(&mut packet, self.context.clone()).await {
                    Ok(Some(outputs)) => outputs,
                    Ok(None) => continue,
                    Err(error) => {
                        visible.push(HandlerOutput::Messages(vec![Message {
                            msg_type: MsgType::Error,
                            text: format!("{}: {error}", packet.metadata.packet_name),
                        }]));
                        continue;
                    }
                };
                for output in outputs {
                    match output {
                        HandlerOutput::Requests(requests) => {
                            for request in requests {
                                if let Request::SetContext(Some(update)) = request {
                                    let mut ctx = self.context.write().await;
                                    update(&mut ctx);
                                    notify_observer(label, &ctx);
                                }
                            }
                        }
                        HandlerOutput::Messages(_) => visible.push(output),
                        // Outgoing packets have their own records. A regenerated
                        // reply may differ and must never be sent or shown twice.
                        _ => {}
                    }
                }
            }
        } else {
            let mut ctx = self.context.write().await;
            for processor in &stream.processors {
                if let Err(error) = processor.replay_outgoing(&mut packet, &mut ctx) {
                    visible.push(HandlerOutput::Messages(vec![Message {
                        msg_type: MsgType::Error,
                        text: format!("{}: {error}", packet.metadata.packet_name),
                    }]));
                }
            }
        }
        visible.push(HandlerOutput::Packets(vec![packet]));
        self.publish(label, visible).await
    }

    #[cfg(feature = "wow-wotlk")]
    async fn legacy(&mut self, row: parser::LogPacket) -> Result<()> {
        use crate::plugins::games::wow::wotlk::realm::PLUGIN_LABEL;
        let ms = row.timestamp_ms.unwrap_or(self.timestamp);
        self.wait_until(ms).await?;
        if self.streams.is_empty() {
            self.begin(0, PLUGIN_LABEL, &[]).await?;
        }
        let packet = row.into_packet();
        if (self.streams[&0].profile.allowed)(&packet) {
            self.packet(0, packet).await?;
        }
        Ok(())
    }
}
