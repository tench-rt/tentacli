//! Optional recording at the packet boundary. Capture has a dedicated bounded
//! queue because the observer broadcast may drop old notifications under load.

mod config;
mod storage;
#[cfg(test)]
mod tests;
mod worker;

pub use config::{Mode, Settings};

use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::client::{CtxMap, Packet, ServerLabel, SessionProfile, SharedContext};
use crate::plugins::utils::session;
use config::Filter;
use storage::{Snapshot, Storage};

pub struct RecordTo(pub Option<PathBuf>);

pub fn filename() -> PathBuf {
    format!(
        "session-{}.ten",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
    )
    .into()
}

#[derive(Default)]
struct Status {
    packets: AtomicU64,
    elapsed_ms: AtomicU64,
    bytes: AtomicU64,
    error: OnceLock<String>,
}

pub struct Summary {
    pub packets: u64,
    pub elapsed_ms: u64,
    pub bytes: u64,
    pub labels: Vec<ServerLabel>,
}

struct Stream {
    profile: SessionProfile,
    id: u16,
    filter: Filter,
    active: AtomicBool,
    seen: AtomicBool,
}

impl Stream {
    fn accepts(&self, packet: &Packet) -> bool {
        (self.profile.allowed)(packet)
            && !self.filter.exclude.contains(&packet.metadata.packet_name)
    }
}

struct Frame {
    elapsed_ms: u64,
    stream: u16,
    tag: u8,
    data: Vec<u8>,
    _permit: OwnedSemaphorePermit,
}

enum Command {
    Frame(Frame),
    Snapshot(oneshot::Sender<Result<Snapshot>>),
    Finish,
}

/// Dropping the owner (including cancellation of Client::run) must wake the
/// blocking writer even when an external context still holds an Arc<Recorder>.
pub struct Worker {
    finish: Option<mpsc::OwnedPermit<Command>>,
    task: JoinHandle<Result<()>>,
}

impl Worker {
    fn stop(&mut self) {
        if let Some(permit) = self.finish.take() {
            permit.send(Command::Finish);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct Recorder {
    pub settings: Settings,
    pub path: Option<PathBuf>,
    clock: Instant,
    streams: HashMap<ServerLabel, Stream>,
    sender: mpsc::Sender<Command>,
    capacity: Arc<Semaphore>,
    status: Arc<Status>,
}

impl Recorder {
    pub fn start(mut settings: Settings, target: Option<RecordTo>) -> Result<(Arc<Self>, Worker)> {
        if target.is_some() {
            settings.mode = Mode::Persistent;
        }
        let mut streams = HashMap::new();
        for (network, profile) in session::networks() {
            let label = network.label();
            let stream = Stream {
                filter: Filter::load(label, &profile)?,
                profile,
                id: u16::try_from(streams.len())?,
                active: AtomicBool::new(false),
                seen: AtomicBool::new(false),
            };
            ensure!(
                streams.insert(label, stream).is_none(),
                "Duplicate session label {label}"
            );
        }

        let path = (settings.mode == Mode::Persistent).then(|| {
            target
                .and_then(|t| t.0)
                .unwrap_or_else(|| settings.directory.join(filename()))
        });
        ensure!(
            path.is_none() || !streams.is_empty(),
            "No game plugin supports recording in this build"
        );
        let storage = Storage::new(&settings, path.as_deref())?;
        let started_ms = chrono::Utc::now().timestamp_millis().try_into()?;
        let clock = Instant::now();
        let mut writer = session::ten::Writer::new(storage, started_ms)?;
        let limit = match settings.mode {
            Mode::Memory => (settings.memory_bytes() / 4) as u64,
            _ => settings.disk_bytes(),
        };
        writer.set_size_limit(limit)?;
        let (sender, receiver) = mpsc::channel(4096);
        let status = Arc::new(Status::default());
        let progress = status.clone();
        // Reserve the termination slot before accepting packets. A full queue
        // must never block cancellation or prevent writing the final index.
        let finish = sender
            .clone()
            .try_reserve_owned()
            .expect("Empty recorder queue");
        let task = tokio::task::spawn_blocking(move || worker::run(writer, receiver, progress));
        let worker = Worker {
            finish: Some(finish),
            task,
        };
        let capacity = Arc::new(Semaphore::new(
            (settings.memory_bytes() / 4).min(32 * 1024 * 1024),
        ));
        Ok((
            Arc::new(Self {
                settings,
                path,
                clock,
                streams,
                sender,
                capacity,
                status,
            }),
            worker,
        ))
    }

    pub fn error(&self) -> Option<&str> {
        self.status.error.get().map(String::as_str)
    }

    pub fn summary(&self) -> Summary {
        let mut labels: Vec<_> = self
            .streams
            .iter()
            .filter(|(_, s)| s.seen.load(Ordering::Relaxed))
            .map(|(label, _)| *label)
            .collect();
        labels.sort_unstable();
        Summary {
            labels,
            packets: self.status.packets.load(Ordering::Relaxed),
            elapsed_ms: self.status.elapsed_ms.load(Ordering::Relaxed),
            bytes: self.status.bytes.load(Ordering::Relaxed),
        }
    }

    pub async fn save(&self, path: PathBuf) -> Result<()> {
        let (reply, snapshot) = oneshot::channel();
        self.sender
            .send(Command::Snapshot(reply))
            .await
            .map_err(|_| anyhow::anyhow!("Recording stopped"))?;
        let snapshot = snapshot.await??;
        tokio::task::spawn_blocking(move || snapshot.save(&path)).await??;
        Ok(())
    }

    pub async fn finish(&self, mut worker: Worker) -> Result<()> {
        worker.stop();
        (&mut worker.task).await??;
        if let Some(error) = self.error() {
            anyhow::bail!("Recording stopped: {error}");
        }
        Ok(())
    }

    fn send(&self, stream: u16, tag: u8, elapsed_ms: u64, data: Vec<u8>) -> Result<()> {
        let permit = self
            .capacity
            .clone()
            .try_acquire_many_owned(data.len().try_into()?)
            .map_err(|_| anyhow::anyhow!("Recording queue byte limit reached"))?;
        let frame = Frame {
            stream,
            tag,
            elapsed_ms,
            data,
            _permit: permit,
        };
        self.sender
            .try_send(Command::Frame(frame))
            .map_err(|e| anyhow::anyhow!("Recording queue: {e}"))
    }

    fn check<T>(&self, result: Result<T>) -> Option<T> {
        result
            .map_err(|error| self.status.error.get_or_init(|| error.to_string()))
            .ok()
    }

    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }

    pub(crate) fn outgoing(&self, label: ServerLabel, packet: &Packet) {
        let Some(stream) = self.streams.get(label) else {
            return;
        };
        if self.error().is_none() && stream.active.load(Ordering::Acquire) && stream.accepts(packet)
        {
            let time = self.now();
            self.check(
                session::outgoing(packet)
                    .and_then(|bytes| self.send(stream.id, session::OUTGOING, time, bytes)),
            );
        }
    }

    pub(crate) fn disconnect(&self, label: ServerLabel) {
        let Some(stream) = self.streams.get(label) else {
            return;
        };
        if stream.active.swap(false, Ordering::AcqRel) && self.error().is_none() {
            self.check(self.send(stream.id, session::END, self.now(), Vec::new()));
        }
    }
}

/// A reader can be reconnected using the same label. Emit a fresh BEGIN only
/// after the configured game packet arrives on this particular connection.
pub(crate) struct Capture {
    recorder: Arc<Recorder>,
    label: ServerLabel,
    begin: Option<Vec<u8>>,
    pending: Option<(u64, Vec<u8>)>,
}

impl Capture {
    pub fn new(ctx: &CtxMap, label: ServerLabel) -> Option<Self> {
        let recorder = ctx.get::<Arc<Recorder>>()?.clone();
        recorder.streams.get(label)?;
        Some(Self {
            recorder,
            label,
            begin: Some(Vec::new()),
            pending: None,
        })
    }

    pub async fn prepare(&mut self, packet: &Packet, context: &SharedContext) {
        let recorder = &self.recorder;
        let stream = &recorder.streams[self.label];
        if recorder.error().is_some() || !stream.accepts(packet) {
            return;
        }
        let elapsed = recorder.now();
        let Some((mut bytes, body)) = recorder.check(session::incoming(packet)) else {
            return;
        };
        if self.begin.is_some() || stream.profile.normalize.is_some() {
            let ctx = context.read().await;
            // Initial context can change between connecting and entering the world,
            // for example when the account owner chooses a character.
            if let Some(begin) = &mut self.begin {
                let Some(info) = recorder.check((stream.profile.describe)(&ctx)) else {
                    return;
                };
                begin.clear();
                begin.extend(self.label.as_bytes());
                begin.push(0);
                begin.extend(info);
            }
            if let Some(normalize) = stream.profile.normalize
                && recorder
                    .check(normalize(&mut bytes[body..], &ctx))
                    .is_none()
            {
                return;
            }
        }
        self.pending = Some((elapsed, bytes));
    }

    // Some processors identify the opcode while parsing the payload.
    pub fn commit(&mut self, packet: &Packet) {
        let Some((elapsed, bytes)) = self.pending.take() else {
            return;
        };
        let recorder = &self.recorder;
        let stream = &recorder.streams[self.label];
        if recorder.error().is_some() || !stream.accepts(packet) {
            return;
        }
        if self.begin.is_some() {
            let start = stream.filter.start_at.as_deref().unwrap_or_default();
            if !start.is_empty() && !(stream.profile.starts)(packet, start) {
                return;
            }
        }
        recorder.check((|| {
            if let Some(begin) = self.begin.take() {
                recorder.send(stream.id, session::BEGIN, elapsed, begin)?;
            }
            recorder.send(stream.id, session::INCOMING, elapsed, bytes)?;
            stream.active.store(true, Ordering::Release);
            stream.seen.store(true, Ordering::Relaxed);
            Ok(())
        })());
    }
}
