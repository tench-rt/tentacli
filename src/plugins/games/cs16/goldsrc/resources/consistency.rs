use anyhow::{Context, Result, ensure};
use md5::{Digest, Md5};
use std::path::{Path, PathBuf};

use super::super::{bsp, channel::Command, munge, state::State, stream::BitWriter};

#[derive(Clone)]
pub struct Check {
    pub position: u32,
    pub name: String,
    pub bounds: bool,
}

#[derive(Clone, Debug)]
pub struct Consistency {
    pub generation: u32,
    pub count: usize,
    pub data: Vec<u8>,
}

// Only inspect game assets in the local Steam installation. Never accept
// paths to configuration, executables, network shares or device files.
fn asset(root: &Path, name: &str) -> Result<PathBuf> {
    let name = name.replace('\\', "/");
    let (stem, extension) = name
        .rsplit_once('.')
        .context("Missing CS asset extension")?;
    let supported = (stem.starts_with("models/") && extension == "mdl")
        || (stem.starts_with("sprites/") && matches!(extension, "spr" | "tga"));
    ensure!(
        supported && name.len() <= 128,
        "Unsupported consistency resource {name}"
    );
    for part in stem.split('/') {
        let lower = part.to_ascii_lowercase();
        ensure!(
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                && !matches!(lower.as_str(), "nul" | "con" | "prn" | "aux")
                && !(lower.len() == 4
                    && (lower.starts_with("com") || lower.starts_with("lpt"))
                    && lower.as_bytes()[3].is_ascii_digit()),
            "Invalid game asset {name}"
        );
    }
    let file = root.join(name).canonicalize()?;
    ensure!(
        file.starts_with(root) && file.is_file(),
        "Invalid game asset location"
    );
    Ok(file)
}

fn response(dir: &Path, generation: i32, checks: Vec<Check>) -> Result<Consistency> {
    // HLDS SV_ParseConsistencyResponse expects a 12-bit resource list
    // index and either six little-endian floats or four bytes of the
    // file's MD5. Compute both forms from the client's actual files.
    let count = checks.len();
    let mut bits = BitWriter::default();
    let mut total = 0u64;
    for check in checks {
        let path =
            asset(dir, &check.name).with_context(|| format!("Cannot verify {}", check.name))?;
        let size = path.metadata()?.len();
        // Client work limits for local file reads, independent of szFileName.
        ensure!(
            size <= 32 * 1024 * 1024,
            "Oversized game asset {}",
            check.name
        );
        total += size;
        ensure!(total <= 128 * 1024 * 1024, "Too many game assets to verify");
        let data = std::fs::read(path)?;
        bits.write(1, 1);
        bits.write(check.position, 12);
        if check.bounds {
            let bounds = super::studio::bounds(&data)
                .with_context(|| format!("Cannot read model {}", check.name))?;
            for value in bounds {
                bits.write(value.to_bits(), 32);
            }
        } else {
            let hash = Md5::digest(&data);
            bits.write(u32::from_le_bytes(hash[..4].try_into()?), 32);
        }
        // Leave space for the channel header and spawn in MAX_MSGLEN.
        ensure!(
            bits.bytes.len() < 3800,
            "GoldSrc file checks require a fragmented response"
        );
    }
    bits.write(0, 1);
    Ok(Consistency {
        generation: generation as u32,
        count,
        data: bits.bytes,
    })
}

pub async fn prepare(state: &mut State, dir: PathBuf) -> Result<()> {
    let Some(checks) = state.response.checks.take() else {
        return Ok(());
    };
    let level = state.level.clone();
    let generation = state.generation;
    let expected_crc = state.map_crc;
    let (crc, files) = tokio::task::spawn_blocking(move || {
        let crc = bsp::local_crc(&dir, &level).with_context(|| {
            format!("{level} is missing or unreadable in cstrike and cstrike_downloads")
        })?;
        ensure!(
            crc == expected_crc,
            "Installed map {level} differs from the server map"
        );
        let files = if checks.is_empty() {
            None
        } else {
            Some(response(&dir, generation, checks)?)
        };
        Ok::<_, anyhow::Error>((crc, files))
    })
    .await??;
    if let Some(files) = files {
        state.response.commands.push(Command::Consistency(files));
    }
    state.response.send(format!(
        "spawn {generation} {}",
        munge::spawn_crc(crc, generation)
    ));
    Ok(())
}
