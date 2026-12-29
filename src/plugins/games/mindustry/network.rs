use std::io::{Error, ErrorKind};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use tokio::net::UdpSocket;
use tokio::sync::mpsc::Sender;
use tokio::time::Instant;

use super::building::Requests;
use super::config::Connection;
use super::connection::Identity;
use super::opcodes::{Framework, Opcode};
use super::world::World;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::client::transport::TransportRead;

pub(super) struct PacketReader;

impl BytesRead for PacketReader {
    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> Result<Packet> {
        // arc.net.NetSerializer prefixes TCP frames with a big-endian unsigned
        // short. UDP already supplies the frame boundary.
        let incomplete = || Error::from(ErrorKind::UnexpectedEof);
        let prefix = buffer.get(..2).ok_or_else(incomplete)?;
        let size = usize::from(u16::from_be_bytes([prefix[0], prefix[1]]));
        let frame = buffer.get(2..2 + size).ok_or_else(incomplete)?;
        let mut packet = decode(frame)?;
        packet.set_packet_size(size + 2);
        Ok(packet)
    }
}

fn decode(frame: &[u8]) -> Result<Packet> {
    let mut packet = Packet::default();
    packet.set_type(PacketType::Incoming);
    packet.set_packet_size(frame.len());
    match frame {
        [0xfe, tag, body @ ..] => {
            let code = u16::from_be_bytes([0xfe, *tag]);
            packet.set_opcode(PacketOpcode::U16(code));
            packet.set_packet_name(
                Framework::get_opcode_name(code)
                    .unwrap_or("UNKNOWN_FRAMEWORK")
                    .into(),
            );
            packet.set_body(body.to_vec());
        }
        [id, hi, lo, compression, payload @ ..] if *id != 0xfe => {
            // ArcNetProvider.PacketSerializer carries the *expanded* byte count.
            // Compression 1 is a raw LZ4 block, not a length-prefixed LZ4 file.
            let size = usize::from(u16::from_be_bytes([*hi, *lo]));
            let body = match compression {
                0 => payload.to_vec(),
                1 => {
                    packet.metadata.decompressed = true;
                    lz4_flex::block::decompress(payload, size)?
                }
                _ => anyhow::bail!("Invalid Mindustry compression {compression}"),
            };
            ensure!(body.len() == size, "Mindustry body length mismatch");
            packet.set_opcode(PacketOpcode::U8(*id));
            packet.set_packet_name(Opcode::get_opcode_name(*id).unwrap_or("UNKNOWN_RPC").into());
            packet.set_body(body);
        }
        _ => anyhow::bail!("Truncated Mindustry frame"),
    }
    Ok(packet)
}

pub(super) struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        let body = packet.outgoing_body()?;
        let mut frame = vec![0, 0];
        match packet.metadata.opcode {
            PacketOpcode::U16(code) if code >> 8 == 0xfe => frame.extend(code.to_be_bytes()),
            PacketOpcode::U8(id) => {
                frame.push(id);
                frame.extend(u16::try_from(body.len())?.to_be_bytes());
                frame.push(0);
            }
            _ => anyhow::bail!("Invalid Mindustry opcode"),
        }
        frame.extend(body);
        let len = u16::try_from(frame.len() - 2)?;
        frame[..2].copy_from_slice(&len.to_be_bytes());
        Ok(frame)
    }
}

// One socket per connection attempt. Offline processors never create a socket.
pub(super) struct Live {
    pub socket: Arc<UdpSocket>,
    pub registration: Option<i32>,
    pub login: Option<Packet>,
    packets: Sender<Vec<Packet>>,
    next_tick: Instant,
    pub requests: Requests,
}

impl Live {
    pub async fn open(
        config: &Connection,
        identity: &Identity,
        packets: Sender<Vec<Packet>>,
    ) -> Result<Self> {
        let peer: SocketAddr = tokio::net::lookup_host(&config.host)
            .await?
            .next()
            .ok_or_else(|| anyhow::anyhow!("No Mindustry address"))?;
        let socket = UdpSocket::bind(if peer.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        })
        .await?;
        socket.connect(peer).await?;
        Ok(Self {
            socket: Arc::new(socket),
            registration: None,
            login: Some(identity.login(&config.name)?),
            packets,
            next_tick: Instant::now() + Duration::from_millis(500),
            requests: Requests::default(),
        })
    }
}

fn transport(error: anyhow::Error) -> AttemptError {
    match error.downcast_ref::<Error>() {
        Some(io) => AttemptError::Disconnected(DisconnectReason::Transport(io.kind())),
        None => AttemptError::Local(error),
    }
}

pub(super) async fn receive(
    rx: &mut dyn TransportRead,
    reader: &mut dyn BytesRead,
    buffer: &mut Vec<u8>,
    context: &SharedContext,
) -> Result<Packet, AttemptError> {
    let mut chunk = [0; 8192];
    let mut datagram = vec![0; 65536];
    loop {
        let (socket, deadline, sample) = {
            let ctx = context.read().await;
            if !buffer.is_empty() {
                match reader.read(buffer, &ctx) {
                    Ok(packet) => {
                        buffer.drain(..packet.metadata.packet_size);
                        return Ok(packet);
                    }
                    Err(error) if reader.is_incomplete(&error) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            let live = ctx
                .get::<Live>()
                .ok_or_else(|| anyhow::anyhow!("Missing Mindustry connection"))?;
            let sample = if live.login.is_none()
                && ctx
                    .get::<World>()
                    .is_some_and(|world| !world.logistics.is_empty())
            {
                live.requests.next
            } else {
                live.next_tick
            };
            (live.socket.clone(), live.next_tick, sample)
        };
        tokio::select! {
            result = rx.read(&mut chunk) => {
                let count = result.map_err(transport)?;
                if count == 0 {
                    return Err(AttemptError::Disconnected(DisconnectReason::PeerClosed));
                }
                buffer.extend_from_slice(&chunk[..count]);
            }
            result = socket.recv(&mut datagram) => {
                let count = result.map_err(|e| transport(e.into()))?;
                // NetServer can broadcast low-priority UDP snapshots before
                // the first TCP stream, or while the previous map is unloading.
                // As in Net.handleClientReceived, ignore them until the world
                // has supplied the content IDs needed to interpret the snapshot.
                if !context.read().await.get::<World>().is_some_and(|world|world.wave.is_some()) {
                    continue;
                }
                let packet = decode(&datagram[..count])?;
                // Registration is acknowledged on TCP only (arc.net.Client).
                if matches!(packet.metadata.opcode, PacketOpcode::U8(_)) {
                    return Ok(packet);
                }
            }
            _ = tokio::time::sleep_until(sample), if sample < deadline => {
                let request = Requests::datagram(&mut *context.write().await)?;
                if let Some(request) = request {
                    socket.send(&request).await.map_err(|e| transport(e.into()))?;
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                let (registration, packets, connected) = {
                    let mut ctx = context.write().await;
                    let live = ctx.get_mut::<Live>().ok_or_else(|| anyhow::anyhow!("Missing Mindustry connection"))?;
                    let connected = live.login.is_none();
                    live.next_tick = Instant::now() + if connected {Duration::from_secs(4)} else {Duration::from_millis(500)};
                    (live.registration, live.packets.clone(), connected)
                };
                if let Some(id) = registration {
                    super::connection::register(&socket, id).await.map_err(transport)?;
                } else if connected {
                    // Keep both channels open without sending movement or control snapshots.
                    socket.send(&Framework::KEEP_ALIVE.to_be_bytes()).await.map_err(|e| transport(e.into()))?;
                    let mut packet = Packet::default();
                    packet.set_type(PacketType::Outgoing);
                    packet.set_opcode(Framework::KEEP_ALIVE.into());
                    packet.set_packet_name("KEEP_ALIVE".into());
                    packets.send(vec![packet]).await.map_err(|_| AttemptError::Command(Echo::Drop))?;
                }
            }
        }
    }
}
