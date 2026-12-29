//! IPv4, unsecured CrabNet as used by the stock TES3MP 0.8.1 server.
//! See RakPeer::ProcessOfflineNetworkPacket and RakPeer::RunUpdateCycle.

mod receive;
mod send;

use anyhow::{Result, bail, ensure};
use std::collections::VecDeque;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use super::opcodes::Opcode;
use super::wire::Writer;

const MAGIC: [u8; 16] = [
    0, 255, 255, 0, 254, 254, 254, 254, 253, 253, 253, 253, 18, 52, 86, 120,
];
const MAX_MTU: usize = 1492;
const HALF: u32 = 1 << 23;

// Datagram, reliability and per-channel ordering indices all wrap at 24 bits.
fn distance(a: u32, b: u32) -> u32 {
    a.wrapping_sub(b) & 0xffffff
}

fn advance(index: u32) -> u32 {
    (index + 1) & 0xffffff
}

fn address(out: &mut Vec<u8>, addr: SocketAddrV4) {
    // SystemAddress complements each IPv4 octet, but not the port.
    out.push(4);
    out.extend(addr.ip().octets().map(|b| !b));
    out.extend(addr.port().to_be_bytes());
}

#[derive(PartialEq, Eq)]
enum Stage {
    Open,
    Negotiate,
    Connect,
    Established,
}

pub(super) struct Link {
    stage: Stage,
    addr: SocketAddrV4,
    guid: u64,
    mtu: usize,
    server_id: [u8; 8],
    start: Instant,
    last_open: Instant,
    tx: send::Sender,
    rx: receive::Receiver,
    pub inbox: VecDeque<Vec<u8>>,
    manifest: Vec<u8>,
}

impl Link {
    pub fn new(addr: SocketAddrV4, guid: u64, manifest: Vec<u8>) -> Self {
        let start = Instant::now();
        let mut this = Self {
            addr,
            guid,
            manifest,
            start,
            last_open: start,
            stage: Stage::Open,
            mtu: MAX_MTU,
            server_id: [0; 8],
            tx: Default::default(),
            rx: Default::default(),
            inbox: VecDeque::new(),
        };
        this.open();
        this
    }

    fn open(&mut self) {
        let mut data = vec![if self.stage == Stage::Open { 5 } else { 7 }];
        data.extend(MAGIC);
        if self.stage == Stage::Open {
            data.push(7); // CRABNET_PROTOCOL_VERSION, distinct from TES3MP's 10.
            data.resize(self.mtu - 28, 0);
        } else {
            address(&mut data, self.addr);
            data.extend((self.mtu as u16).to_be_bytes());
            data.extend(self.guid.to_be_bytes());
        }
        self.tx.out.push(data);
        self.last_open = Instant::now();
    }

    fn time(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn tick(&mut self) -> Result<()> {
        if matches!(self.stage, Stage::Open | Stage::Negotiate)
            && self.last_open.elapsed() >= Duration::from_millis(500)
        {
            self.open();
        }
        self.tx.tick(Instant::now())
    }

    pub fn take_output(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.tx.out)
    }

    pub fn disconnect(&self) -> Option<Vec<u8>> {
        (self.stage == Stage::Established).then(|| self.tx.disconnect())
    }

    pub fn receive(&mut self, data: &[u8]) -> Result<()> {
        let Some(&id) = data.first() else {
            return Ok(());
        };
        match id {
            6 if self.stage == Stage::Open => {
                ensure!(
                    data.len() == 28 && data[1..17] == MAGIC,
                    "Invalid CrabNet open reply"
                );
                self.server_id.copy_from_slice(&data[17..25]);
                ensure!(data[25] == 0, "Secured CrabNet links are unsupported");
                self.mtu = u16::from_be_bytes([data[26], data[27]]) as usize;
                ensure!((576..=MAX_MTU).contains(&self.mtu), "Invalid CrabNet MTU");
                self.stage = Stage::Negotiate;
                self.open();
            }
            8 if self.stage == Stage::Negotiate => {
                ensure!(
                    data.len() == 35
                        && data[1..17] == MAGIC
                        && data[17..25] == self.server_id
                        && data[25] == 4
                        && data[34] == 0,
                    "Invalid CrabNet connection reply"
                );
                let mtu = u16::from_be_bytes([data[32], data[33]]) as usize;
                ensure!(
                    (576..=self.mtu).contains(&mtu),
                    "Invalid negotiated CrabNet MTU"
                );
                self.mtu = mtu;
                let mut req = vec![9]; // ID_CONNECTION_REQUEST
                req.extend(self.guid.to_be_bytes());
                req.extend(self.time().to_be_bytes());
                req.push(0); // No CrabNet security extension.
                // Networking::connect and openmw-mp/main.cpp concatenate the game
                // version, protocol and full commit from resources/version.
                req.extend(b"0.8.11068954091c54d0596037c4fb54d2812313b7582a1");
                self.tx.reliable(None, &req, req.len() * 8, self.mtu)?;
                self.stage = Stage::Connect;
            }
            17 | 18 | 20 | 23..=26 => reject(id)?,
            0x80..=0xff if matches!(self.stage, Stage::Connect | Stage::Established) => {
                if id & 0x60 != 0 {
                    self.tx.feedback(&data[1..], id & 0x40 != 0)?;
                } else {
                    ensure!(data.len() >= 4, "Short CrabNet datagram");
                    let number = u32::from_le_bytes([data[1], data[2], data[3], 0]);
                    self.tx.acknowledge(number);
                    for payload in self.rx.receive(&data[4..])? {
                        self.message(payload)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn message(&mut self, body: Vec<u8>) -> Result<()> {
        match body[0] {
            16 if self.stage == Stage::Connect => {
                // ID_CONNECTION_REQUEST_ACCEPTED contains the external IPv4
                // address, a u16 index, ten LAN addresses and two u64 clocks.
                ensure!(
                    body.len() == 96 && body[1] == 4,
                    "Invalid CrabNet acceptance"
                );
                let mut ready = vec![19]; // ID_NEW_INCOMING_CONNECTION
                address(&mut ready, self.addr);
                for _ in 0..10 {
                    address(
                        &mut ready,
                        SocketAddrV4::new(std::net::Ipv4Addr::UNSPECIFIED, 0),
                    );
                }
                ready.extend(&body[88..]); // Echo the server clock in milliseconds.
                ready.extend(self.time().to_be_bytes());
                self.tx
                    .reliable(Some(0), &ready, ready.len() * 8, self.mtu)?;
                self.tx
                    .reliable(Some(0), &self.manifest, self.manifest.len() * 8, self.mtu)?;
                self.stage = Stage::Established;
            }
            17 | 18 | 20 | 23..=26 => reject(body[0])?,
            Opcode::ID_CONNECTED_PING if body.len() == 9 => {
                self.tx.pong(&body[1..], self.time());
                self.inbox.push_back(body);
            }
            Opcode::ID_CONNECTED_PONG | Opcode::ID_DISCONNECTION_NOTIFICATION => {
                self.inbox.push_back(body)
            }
            id if id >= 136 && self.stage == Stage::Established => self.inbox.push_back(body),
            _ => {}
        }
        Ok(())
    }

    pub fn join(&mut self, handshake: Writer, info: Writer, loaded: Writer) -> Result<()> {
        ensure!(self.stage == Stage::Established, "CrabNet not connected");
        // System traffic uses channel 0. Player identity uses channel 2.
        for (channel, msg) in [(0, handshake), (2, info), (0, loaded)] {
            self.tx
                .reliable(Some(channel), &msg.bytes, msg.bits, self.mtu)?;
        }
        Ok(())
    }
}

fn reject(code: u8) -> Result<()> {
    let reason = match code {
        18 => "already connected",
        20 => "server full",
        23 => "connection banned",
        24 => "TES3MP version mismatch (expected the official 0.8.1 build)",
        25 => "incompatible CrabNet protocol (expected 7)",
        26 => "reconnected too soon",
        _ => "connection attempt failed",
    };
    bail!("TES3MP: {reason}")
}
