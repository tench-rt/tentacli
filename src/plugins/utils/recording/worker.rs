use anyhow::{Result, ensure};
use std::io;
use std::sync::{Arc, atomic::Ordering};
use tokio::sync::mpsc::Receiver;

use super::{Command, Status, Storage};
use crate::plugins::utils::session::ten::{Record, Writer};
use crate::plugins::utils::session::{INCOMING, OUTGOING};

pub fn run(
    mut writer: Writer<Storage>,
    mut receiver: Receiver<Command>,
    status: Arc<Status>,
) -> Result<()> {
    let result = record(&mut writer, &mut receiver, &status).and_then(|_| Ok(writer.finish()?));
    if let Err(error) = &result {
        status.error.get_or_init(|| error.to_string());
    }
    result.map(|_| ())
}

fn record(
    writer: &mut Writer<Storage>,
    receiver: &mut Receiver<Command>,
    status: &Status,
) -> Result<()> {
    let mut time = 0;
    let mut packets = 0;
    let mut committed = (0, 0);
    let mut full = false;
    loop {
        let command = receiver.blocking_recv().unwrap_or(Command::Finish);
        let previous = writer.committed_size();
        let result = match &command {
            Command::Frame(frame) if !full => {
                // Concurrent readers may finish processing in a different order.
                let elapsed_ms = time.max(frame.elapsed_ms);
                let row = Record {
                    elapsed_ms,
                    stream: frame.stream,
                    tag: frame.tag,
                    data: &frame.data,
                };
                let result = writer.push(row);
                if writer.committed_size() != previous {
                    committed = (packets, time);
                }
                if result.is_ok() {
                    time = elapsed_ms;
                    if matches!(frame.tag, INCOMING | OUTGOING) {
                        packets += 1;
                    }
                }
                result.map(|_| ())
            }
            Command::Frame(_) => continue,
            Command::Snapshot(_) | Command::Finish => writer.flush(),
        };
        if let Err(error) = result {
            // A configured limit discards the unfinished block only. An OS
            // write failure may have written a partial block, so stop immediately.
            if error.kind() != io::ErrorKind::StorageFull || error.raw_os_error().is_some() {
                if let Command::Snapshot(reply) = command {
                    let _ = reply.send(Err(anyhow::anyhow!("{error}")));
                }
                return Err(error.into());
            }
            full = true;
            status.error.get_or_init(|| error.to_string());
            (packets, time) = committed;
        }
        status.packets.store(packets, Ordering::Relaxed);
        status.elapsed_ms.store(time, Ordering::Relaxed);
        status
            .bytes
            .store(writer.committed_size(), Ordering::Relaxed);
        match command {
            Command::Frame(_) => {}
            Command::Finish => return Ok(()),
            Command::Snapshot(reply) => {
                committed = (packets, time);
                let snapshot = (|| {
                    ensure!(packets > 0, "No game packets recorded");
                    let checkpoint = writer.checkpoint()?;
                    Ok(writer.output().snapshot(checkpoint))
                })();
                let _ = reply.send(snapshot);
            }
        }
    }
}
