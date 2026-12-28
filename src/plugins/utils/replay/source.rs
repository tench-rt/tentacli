use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::PathBuf;
use tokio::sync::mpsc::Sender;

use super::Input;
use crate::client::ConfigParser;
use crate::plugins::utils::session::ten;

#[derive(Debug, Clone, Deserialize)]
pub struct ReplayCfg {
    #[serde(alias = "session_path")]
    pub world_log_path: String,
    #[serde(default)]
    pub opcodes: Vec<String>,
    #[serde(default)]
    pub dedup: bool,
    #[serde(default)]
    pub realtime: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub replay: Option<ReplayCfg>,
}

impl ReplayCfg {
    pub fn load(input: Input) -> Result<Self> {
        if let Some(path) = input.path {
            return Ok(Self {
                world_log_path: path
                    .into_os_string()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Invalid replay path"))?,
                opcodes: Vec::new(),
                dedup: false,
                realtime: input.realtime.unwrap_or(true),
            });
        }
        let config: Config = ConfigParser::parse_from_file("replay/replay.toml")?;
        let mut replay = config.replay.context("Missing [replay]")?;
        if let Some(realtime) = input.realtime {
            replay.realtime = realtime;
        }
        Ok(replay)
    }

    pub fn read(self, tx: Sender<Batch>) -> Result<()> {
        let path = PathBuf::from(&self.world_log_path);
        let mut file = File::open(&path).context("Cannot open replay file")?;
        let mut prefix = [0; 3];
        let is_ten = file.read_exact(&mut prefix).is_ok() && prefix == *b"TEN";
        if !is_ten
            && !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ten"))
        {
            #[cfg(feature = "wow-wotlk")]
            return self.read_legacy(tx);
            #[cfg(not(feature = "wow-wotlk"))]
            anyhow::bail!("World.log replay requires the wow-wotlk feature");
        }

        file.rewind()?;
        let mut reader = ten::Reader::open(file)?;
        ensure!(
            !reader.index().is_empty(),
            "No complete blocks in TEN session"
        );
        if reader.recovered() && tx.blocking_send(Batch::Recovered).is_err() {
            return Ok(());
        }
        for index in 0..reader.index().len() {
            let block = reader
                .read_block(index)
                .with_context(|| format!("Invalid TEN block {index}"))?;
            if tx
                .blocking_send(Batch::Ten(reader.started_ms(), block))
                .is_err()
            {
                break;
            }
        }
        Ok(())
    }

    #[cfg(feature = "wow-wotlk")]
    fn read_legacy(self, tx: Sender<Batch>) -> Result<()> {
        use super::parser::WorldLogReader;

        let mut reader = WorldLogReader::open(&self.world_log_path, &self.opcodes, self.dedup)?;
        let mut packets = Vec::new();
        let mut size = 0;
        let mut matched = false;
        while !tx.is_closed() {
            let Some(packet) = reader.next_packet()? else {
                break;
            };
            matched = true;
            size += packet.payload.len();
            packets.push(packet);
            if packets.len() >= 256 || size >= 1024 * 1024 {
                if tx
                    .blocking_send(Batch::Legacy(std::mem::take(&mut packets)))
                    .is_err()
                {
                    return Ok(());
                }
                size = 0;
            }
        }
        ensure!(
            matched || tx.is_closed(),
            "No matching packets in World.log"
        );
        if !packets.is_empty() {
            let _ = tx.blocking_send(Batch::Legacy(packets));
        }
        Ok(())
    }
}

pub enum Batch {
    Recovered,
    Ten(u64, ten::Block),
    #[cfg(feature = "wow-wotlk")]
    Legacy(Vec<super::parser::LogPacket>),
}
