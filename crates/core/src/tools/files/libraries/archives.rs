//! Unpacks archives with sources.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use tempfile::TempDir;

use super::zip::files;
use crate::protocol::WorkspacePath;

/// The most that is unpacked of one archive, in bytes. The largest libraries have a tenth of it.
const MOST_BYTES: u64 = 500 * 1024 * 1024;

/// Archives that were unpacked. They are deleted when the app closes.
#[derive(Default)]
pub struct Archives(Mutex<BTreeMap<PathBuf, TempDir>>);

impl Archives {
    /// The folder with what is in an archive. It waits for the disk.
    pub fn folder(&self, archive: &Path) -> io::Result<PathBuf> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(folder) = known.get(archive) {
            return Ok(folder.path().into());
        }
        let folder = unpack(archive)?;
        let path = folder.path().into();
        known.insert(archive.into(), folder);
        Ok(path)
    }
}

/// Leaves out folders, and names that lead outside.
fn unpack(archive: &Path) -> io::Result<TempDir> {
    let folder = TempDir::new()?;
    let archive = fs::read(archive)?;
    let mut room = MOST_BYTES;
    for file in files(&archive)? {
        let Ok(name) = WorkspacePath::new(&file.name) else {
            continue;
        };
        if file.name.ends_with('/') {
            continue;
        }
        let text = file.unpack(room)?;
        room -= text.len() as u64;
        if room == 0 {
            return Err(io::Error::other("the archive is too large"));
        }
        let path = folder.path().join(name.as_str());
        fs::create_dir_all(path.parent().unwrap_or(folder.path()))?;
        fs::write(path, text)?;
    }
    Ok(folder)
}
