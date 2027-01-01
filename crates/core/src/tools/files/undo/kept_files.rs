//! The folder in which an attempt keeps files.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use ignore::WalkBuilder;

use crate::{
    protocol::{FileVersion, PointId, WorkspacePath},
    tools::files::{disk_files::content, interface::version_of},
};

/// The size of a file and when it was changed. Different when the content is, without reading it.
pub(super) type Stamp = (u64, SystemTime);

/// Where an attempt keeps its files.
#[derive(Clone)]
pub(super) struct KeptFiles(PathBuf);

impl KeptFiles {
    /// Uses this folder, and makes it when it is missing.
    pub fn new(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        Ok(Self(folder.into()))
    }

    pub fn log(&self) -> PathBuf {
        self.0.join("log")
    }

    /// The file as it was before the attempt.
    pub fn original(&self, path: &WorkspacePath) -> PathBuf {
        self.0.join("originals").join(path.as_str())
    }

    /// The file as it was when the workspace was last looked at.
    pub fn copy(&self, path: &WorkspacePath) -> PathBuf {
        self.0.join("copy").join(path.as_str())
    }

    /// What is kept for a point.
    pub fn point(&self, point: PointId) -> PathBuf {
        self.0.join("points").join(point.0.to_string())
    }

    /// Every file in the copy.
    pub fn copied(&self) -> BTreeSet<WorkspacePath> {
        let copy = self.0.join("copy");
        let mut all = WalkBuilder::new(&copy);
        // The copy holds `.gitignore` files, and they must not count here.
        let files = all.standard_filters(false).build().flatten();
        let files = files.filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()));
        let path = |entry: ignore::DirEntry| {
            let path = entry.path().strip_prefix(&copy).ok()?.to_str()?;
            WorkspacePath::new(path).ok()
        };
        files.filter_map(path).collect()
    }

    /// Removes the copy of the workspace. The originals stay.
    pub fn remove_copy(&self) -> io::Result<()> {
        match fs::remove_dir_all(self.0.join("copy")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            Ok(()) | Err(_) => Ok(()),
        }
    }

    /// Copies a file with its date and permissions. It is complete or not there, also after a crash. On most Macs and
    /// some other systems the copy takes no room until one of the two changes.
    pub fn keep(&self, from: &Path, to: &Path) -> io::Result<()> {
        let unfinished = self.0.join("unfinished");
        remove(&unfinished)?;
        // Read first: when the file changes in the meantime, its date will not fit and it is looked at again.
        let changed = fs::metadata(from)?.modified()?;
        fs::copy(from, &unfinished)?;
        // Some systems keep the date and some do not. Not for a file that may not be written. Its copy then looks changed, and its content is compared.
        if let Ok(copy) = File::options().write(true).open(&unfinished) {
            copy.set_modified(changed)?;
        }
        fs::create_dir_all(to.parent().unwrap_or(to))?;
        fs::rename(&unfinished, to)
    }

    /// Notes when a look at the workspace begins. The time comes from the disk, as that of new files does.
    pub fn begin_look(&self) -> io::Result<()> {
        fs::write(self.0.join("looking"), "")
    }

    /// The look is complete.
    pub fn end_look(&self) -> io::Result<()> {
        fs::rename(self.0.join("looking"), self.0.join("looked"))
    }

    /// When the last complete look began.
    pub fn last_look(&self) -> Option<SystemTime> {
        fs::metadata(self.0.join("looked")).ok()?.modified().ok()
    }
}

/// The stamp of a file. `None` when there is none.
pub(super) fn stamp(file: &Path) -> Option<Stamp> {
    let about = fs::symlink_metadata(file).ok()?;
    let changed = about.modified().ok()?;
    about.is_file().then_some((about.len(), changed))
}

/// The version of what a file holds. `None` when it does not exist.
pub(super) fn version(file: &Path) -> io::Result<Option<FileVersion>> {
    Ok(content(file)?.as_deref().map(version_of))
}

/// Removes a file, if there is one.
pub(super) fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}
