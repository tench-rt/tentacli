use std::fs::File;
use std::io::{self, Seek, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::plugins::utils::session::ten::Checkpoint;
use tempfile::NamedTempFile;

use super::{Mode, Settings};

/// The reader has its own file position and stays bound to the same file if
/// the user renames or replaces the recording while a session is running.
type Reader = Arc<Mutex<File>>;

pub enum Storage {
    Ram { data: Vec<u8>, spill_at: usize },
    Disk { file: File, reader: Reader },
}

impl Storage {
    pub fn new(settings: &Settings, path: Option<&Path>) -> io::Result<Self> {
        if let Some(path) = path {
            let temp = new_file(path)?;
            let reader = Arc::new(Mutex::new(temp.reopen()?));
            // Give persistent recordings their final name immediately so that
            // complete blocks can be recovered after an unexpected exit.
            let file = temp.persist_noclobber(path).map_err(|e| e.error)?;
            return Ok(Self::Disk { file, reader });
        }
        let spill_at = match settings.mode {
            Mode::Temporary => settings.memory_bytes() / 4,
            _ => usize::MAX,
        };
        Ok(Self::Ram {
            data: Vec::new(),
            spill_at,
        })
    }

    pub fn snapshot(&self, checkpoint: Checkpoint) -> Snapshot {
        let source = match self {
            Self::Ram { data, .. } => Source::Ram(data.clone()),
            Self::Disk { reader, .. } => Source::Disk(reader.clone()),
        };
        Snapshot { checkpoint, source }
    }
}

impl Write for Storage {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Self::Ram { data, spill_at } = self
            && data.len().saturating_add(buf.len()) > *spill_at
        {
            let temp = NamedTempFile::new()?;
            let reader = Arc::new(Mutex::new(temp.reopen()?));
            let mut file = temp.into_file();
            file.write_all(data)?;
            *self = Self::Disk { file, reader };
        }
        match self {
            Self::Ram { data, .. } => data.write(buf),
            Self::Disk { file, .. } => file.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Ram { .. } => Ok(()),
            Self::Disk { file, .. } => file.flush(),
        }
    }
}

fn new_file(path: &Path) -> io::Result<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    NamedTempFile::new_in(dir)
}

enum Source {
    Ram(Vec<u8>),
    Disk(Reader),
}

pub struct Snapshot {
    source: Source,
    checkpoint: Checkpoint,
}

impl Snapshot {
    pub fn save(self, path: &Path) -> io::Result<()> {
        let mut dest = new_file(path)?;
        match self.source {
            Source::Ram(bytes) => self.checkpoint.copy_to(bytes.as_slice(), &mut dest)?,
            Source::Disk(reader) => {
                let mut file = reader
                    .lock()
                    .map_err(|_| io::Error::other("Session file unavailable"))?;
                file.rewind()?;
                self.checkpoint.copy_to(&*file, &mut dest)?;
            }
        }
        dest.as_file().sync_all()?;
        dest.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(())
    }
}
