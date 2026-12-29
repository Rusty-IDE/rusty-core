//! Replaces, creates and removes files: all of them or none.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use super::{choice::refused, disk_files::file_error, ChangeRefused, FileError};
use crate::protocol::WorkspacePath;

/// One file, ready to be changed.
pub(super) struct Swap {
    path: WorkspacePath,
    file: PathBuf,
    before: Option<Vec<u8>>,
    /// The new content, in a file of its own. `None` when the file is removed, or once it is in place.
    new: Option<NamedTempFile>,
}

impl Swap {
    /// Creates or replaces a file. It gets the permissions of the file `like`, if that exists. The new content is
    /// written beside it at once, because that is what can go wrong, such as on a full disk.
    pub fn write(
        path: &WorkspacePath,
        file: PathBuf,
        before: Option<Vec<u8>>,
        (new, like): (&[u8], &Path),
    ) -> Result<Self, ChangeRefused> {
        let new = beside(&file, new, like).map_err(|error| refused(path, file_error(error)))?;
        Ok(Self {
            path: path.clone(),
            file,
            before,
            new: Some(new),
        })
    }

    /// Removes a file.
    pub fn remove(path: &WorkspacePath, file: PathBuf, before: Option<Vec<u8>>) -> Self {
        Self {
            path: path.clone(),
            file,
            before,
            new: None,
        }
    }

    /// Replaces the file in one move, so it is never half written.
    fn put_in_place(&mut self) -> io::Result<()> {
        match self.new.take() {
            Some(new) => new.persist(&self.file).map(|_| ()).map_err(io::Error::from),
            None => fs::remove_file(&self.file),
        }
    }

    fn take_back(&self) -> io::Result<()> {
        match &self.before {
            Some(before) => write_whole(&self.file, before),
            None => fs::remove_file(&self.file),
        }
    }
}

/// Puts all of them in place. When one fails, those before it are taken back, and it says which could not be, because
/// those did change.
pub(super) fn swap_all(mut swaps: Vec<Swap>) -> Result<(), ChangeRefused> {
    for number in 0..swaps.len() {
        let Err(error) = swaps[number].put_in_place() else {
            continue;
        };
        let mut problems = vec![(swaps[number].path.clone(), file_error(error))];
        problems.extend(swaps[..number].iter().filter_map(|swap| {
            let error = swap.take_back().err()?;
            let text = format!("it was changed and could not be put back: {error}");
            Some((swap.path.clone(), FileError::Unavailable(text)))
        }));
        return Err(ChangeRefused { problems });
    }
    Ok(())
}

/// Creates or replaces a file in one move, so it is complete or as before, also after a crash.
pub(in crate::tools) fn write_whole(file: &Path, content: &[u8]) -> io::Result<()> {
    beside(file, content, file)?.persist(file)?;
    Ok(())
}

/// Writes the content into a new file in the same folder.
fn beside(file: &Path, content: &[u8], like: &Path) -> io::Result<NamedTempFile> {
    let folder = file.parent().unwrap_or(file);
    fs::create_dir_all(folder)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".rusty-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // What every new file gets. The system takes away what the user does not want.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut new = builder.tempfile_in(folder)?;
    new.write_all(content)?;
    if let Ok(old) = fs::metadata(like) {
        new.as_file().set_permissions(old.permissions())?;
    }
    new.as_file().sync_all()?;
    Ok(new)
}
