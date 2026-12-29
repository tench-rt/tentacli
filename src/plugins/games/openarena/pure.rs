//! Inspect installed PK3s once per gamestate for pure validation and map annotations.

use anyhow::{Context, Result, ensure};
use md4::{Digest, Md4};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

use super::config::Game;
use super::map::{self, MapData};
use super::world::{GameState, info};

struct Pak {
    map: Option<(PathBuf, usize)>,
    checksum: i32,
    pure: i32,
    cgame: bool,
    ui: bool,
}

pub fn checksum(bytes: &[u8]) -> i32 {
    block_checksum(&Md4::digest(bytes))
}

// Com_BlockChecksum folds the four little-endian words of the MD4 digest.
pub fn block_checksum(digest: &[u8]) -> i32 {
    let (words, _) = digest.as_chunks::<4>();
    words
        .iter()
        .fold(0, |sum, &word| sum ^ i32::from_le_bytes(word))
}

impl Pak {
    fn read(path: &Path, feed: u32, map_name: &str) -> Result<Self> {
        let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
        let mut header = feed.to_le_bytes().to_vec();
        let mut cgame = false;
        let mut ui = false;
        let mut map = None;
        // The engine hashes the CRCs of nonempty entries in directory order.
        for index in 0..archive.len() {
            let entry = archive.by_index_raw(index)?;
            if entry.size() > 0 {
                // PK3 lookups fold ASCII case without decoding unrelated entry names.
                let name = entry.name_raw();
                if name.eq_ignore_ascii_case(map_name.as_bytes()) {
                    map = Some((path.to_owned(), index));
                }
                header.extend(entry.crc32().to_le_bytes());
                cgame |= name.eq_ignore_ascii_case(b"vm/cgame.qvm");
                ui |= name.eq_ignore_ascii_case(b"vm/ui.qvm");
            }
        }
        Ok(Self {
            checksum: checksum(&header[4..]),
            pure: checksum(&header),
            cgame,
            ui,
            map,
        })
    }
}

fn directory(path: Option<PathBuf>, protocol: u16) -> Result<PathBuf> {
    if let Some(path) = path {
        return Ok(path);
    }
    let candidates = if protocol == 68 {
        [
            "baseq3",
            "/usr/share/games/quake3/baseq3",
            "/usr/local/games/quake3/baseq3",
        ]
    } else {
        [
            "baseoa",
            "/usr/share/games/openarena/baseoa",
            "/usr/local/games/openarena/baseoa",
        ]
    };
    candidates
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_dir())
        .context("Set game.pak_dir to the local game directory")
}

fn scan(config: &Game, feed: u32, map: &str) -> Result<HashMap<i32, Pak>> {
    let dir = directory(config.pak_dir.clone(), config.protocol)?;
    let mut local = HashMap::new();
    let map_name = format!("maps/{map}.bsp");
    for entry in fs::read_dir(&dir).context("Cannot read game.pak_dir")? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pk3"))
            && path.is_file()
        {
            let pak = Pak::read(&path, feed, &map_name).context("Cannot inspect a local PK3")?;
            local.insert(pak.checksum, pak);
        }
    }
    Ok(local)
}

fn read_map(game: &GameState, local: &HashMap<i32, Pak>, allowed: &str) -> Result<MapData> {
    // Non-pure servers can leave sv_paks empty. ioquake3 also lists
    // referenced PK3s in search order, including patched copies of a BSP.
    let order = if allowed.trim().is_empty() {
        info(game.config(1), "sv_referencedPaks").unwrap_or_default()
    } else {
        allowed
    };
    let source = if order.trim().is_empty() {
        // Without the server's load order we cannot choose between overrides.
        let mut maps = local.values().filter_map(|pak| pak.map.as_ref());
        let first = maps.next();
        ensure!(maps.next().is_none(), "Ambiguous local map");
        first
    } else {
        order
            .split_ascii_whitespace()
            .find_map(|s| local.get(&s.parse().ok()?)?.map.as_ref())
    };
    let (path, index) = source.context("No matching local map")?;
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let checksum = [game.config(1), game.config(0)]
        .into_iter()
        .find_map(|s| info(s, "sv_mapChecksum"))
        .map(str::parse::<i32>)
        .transpose()?;
    map::read(archive.by_index(*index)?, checksum)
}

pub fn load(config: &Game, game: &GameState, feed: u32) -> Result<(Option<String>, MapData)> {
    let system = game.config(1);
    let allowed = info(system, "sv_paks").unwrap_or_default();
    let pure = info(system, "sv_pure") == Some("1");
    let local = match scan(config, feed, game.map()) {
        Ok(paks) => paks,
        Err(_) if !pure => return Ok((None, MapData::default())),
        Err(error) => return Err(error),
    };
    let reply = if pure {
        let referenced = info(system, "sv_referencedPaks").unwrap_or_default();
        Some(command(&local, game.server_id, feed, allowed, referenced)?)
    } else {
        None
    };
    // A missing map or unsupported BSP must never prevent observation.
    Ok((reply, read_map(game, &local, allowed).unwrap_or_default()))
}

fn command(
    local: &HashMap<i32, Pak>,
    server_id: u32,
    feed: u32,
    allowed: &str,
    referenced: &str,
) -> Result<String> {
    // The server's pak order also determines which cgame/UI override wins.
    let mut cgame = None;
    let mut ui = None;
    let mut loaded = HashMap::new();
    for id in allowed.split_ascii_whitespace() {
        let id = id.parse::<i32>()?;
        if let Some(pak) = local.get(&id) {
            if pak.cgame {
                cgame.get_or_insert(pak.pure);
            }
            if pak.ui {
                ui.get_or_insert(pak.pure);
            }
            loaded.insert(id, pak.pure);
        }
    }
    let cgame = cgame.context("Check game.pak_dir (no cgame match)")?;
    let ui = ui.context("Check game.pak_dir (no UI match)")?;
    let mut checks = vec![];
    for id in referenced.split_ascii_whitespace() {
        let id = id.parse::<i32>()?;
        let value = *loaded
            .get(&id)
            .context("Check game.pak_dir (missing required pack)")?;
        if !checks.contains(&value) {
            checks.push(value);
        }
    }
    ensure!(
        !checks.is_empty(),
        "No referenced PK3 files advertised by pure server"
    );
    let mut cmd = format!("cp {} {cgame} {ui} @", server_id as i32);
    let mut check = feed as i32 ^ checks.len() as i32;
    for value in checks {
        check ^= value;
        cmd.push_str(&format!(" {value}"));
    }
    Ok(format!("{cmd} {check}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn referenced_paks_select_the_active_map_when_sv_paks_is_empty() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut game = GameState::default();
        game.update(0, r"\mapname\test")?;
        let mut local = HashMap::new();
        let mut ids = Vec::new();
        for (index, bytes) in [b"old map".as_slice(), b"IBSP\x2e\0\0\0"]
            .into_iter()
            .enumerate()
        {
            let path = dir.path().join(format!("{index}.pk3"));
            let mut archive = ZipWriter::new(File::create(&path)?);
            archive.start_file("maps/test.bsp", SimpleFileOptions::default())?;
            archive.write_all(bytes)?;
            archive.write_all(&[0; 136])?;
            archive.finish()?;
            let pak = Pak::read(&path, 0, "maps/test.bsp")?;
            ids.push(pak.checksum);
            local.insert(pak.checksum, pak);
        }
        assert!(read_map(&game, &local, "").is_err());
        game.update(
            1,
            &format!(
                r"\sv_serverid\1\sv_pure\0\sv_referencedPaks\{} {} ",
                ids[1], ids[0]
            ),
        )?;
        read_map(&game, &local, "")?;
        assert!(read_map(&game, &local, &ids[0].to_string()).is_err());
        Ok(())
    }

    #[test]
    fn pure_requires_matching_client_files_and_uses_the_current_feed() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("client.PK3");
        let mut archive = ZipWriter::new(File::create(&path)?);
        for name in ["VM/CgAmE.QVM", "vm/UI.qvm", "Maps/TEST.bsp"] {
            archive.start_file(name, SimpleFileOptions::default())?;
            archive.write_all(name.as_bytes())?;
        }
        archive.finish()?;
        let first = Pak::read(&path, 77, "maps/test.bsp")?;
        let second = Pak::read(&path, 78, "maps/test.bsp")?;
        assert_eq!(first.checksum, second.checksum);
        assert_ne!(first.pure, second.pure);
        assert!(first.map.is_some());
        let allowed = first.checksum.to_string();
        let pure = first.pure;
        let local = HashMap::from([(first.checksum, first)]);
        let cp = command(&local, 123, 77, &allowed, &allowed)?;
        assert_eq!(
            cp,
            format!("cp 123 {pure} {pure} @ {pure} {}", 77 ^ pure ^ 1)
        );
        assert!(command(&local, 123, 77, &allowed, "1").is_err());
        assert!(command(&local, 123, 77, "1", &allowed).is_err());
        Ok(())
    }
}
