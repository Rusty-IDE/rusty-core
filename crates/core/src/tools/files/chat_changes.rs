//! The changes of one chat that the user can still keep or undo.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    disk_files::{content, file_error},
    swap::write_whole,
    Attempt, Changes, ChoiceError, Decisions, DiskFiles, FileError, Part, PartChoice, Place,
    Settled, VirtualFiles,
};
use crate::protocol::{ConversationId, EntryNumber, PointId};

/// Everything that is still open in a chat, in a folder of its own:
///
/// ```text
/// first          the entry of the chat with which the work began
/// virtual.json   changes of virtual mode, which are not in the project yet
/// log, ...       what an attempt changed for real, see `undo`
/// ```
///
/// It is there from the first run until the work is kept or undone. There are never both kinds of changes, because
/// [`WorkspaceFolder`](crate::tools::WorkspaceFolder) refuses to change the mode in between.
///
/// Only one of these may be used at a time for a chat, so its caller holds the lease of the chat.
pub struct ChatChanges {
    folder: PathBuf,
    files: DiskFiles,
}

impl ChatChanges {
    /// `folder` holds the changes of all chats. It must be hidden, ignored by Git, and best on the same disk as `files`.
    pub fn new(folder: &Path, conversation: ConversationId, files: DiskFiles) -> Self {
        let folder = folder.join(conversation.0.to_string());
        Self { folder, files }
    }

    /// Notes that work begins with this entry. Does nothing when earlier work is still open, because the new run goes on
    /// with it, also with work that is finished but that the user has not decided about. Only when nothing is left of that in the files, such as
    /// after the user took it back with Git, is there nothing to go on with.
    pub fn begin(&self, first: EntryNumber) -> Result<(), FileError> {
        if self.first()?.is_some() {
            let attempt = self.attempt()?;
            if !attempt.is_finished() || attempt.has_changes() {
                return Ok(());
            }
            self.forget()?;
        }
        write_whole(&self.first_file(), first.0.to_string().as_bytes()).map_err(file_error)
    }

    /// The entry with which the open work began. `None` when nothing is open.
    pub fn first(&self) -> Result<Option<EntryNumber>, FileError> {
        let Some(number) = content(&self.first_file()).map_err(file_error)? else {
            return Ok(None);
        };
        let number = String::from_utf8_lossy(&number).parse();
        let damaged = |_| FileError::Unavailable("the note about open changes is damaged".into());
        number.map(EntryNumber).map(Some).map_err(damaged)
    }

    /// The changes made for real.
    pub fn attempt(&self) -> Result<Attempt, FileError> {
        Attempt::open(&self.folder, self.files.clone())
    }

    /// The files with the changes of virtual mode on top.
    pub fn virtual_files(&self) -> Result<VirtualFiles, FileError> {
        VirtualFiles::open(&self.folder.join("virtual.json"), self.files.clone())
    }

    /// Everything that is open, of either kind.
    pub async fn all(&self) -> Result<Changes, ChoiceError> {
        let virtual_files = self.virtual_files()?;
        if virtual_files.is_empty() {
            return Ok(self.attempt()?.changes().await?);
        }
        Ok(Changes {
            files: virtual_files.waiting().await?,
            place: Place::OnlyInTheChat,
            may_be_more: false,
            run_finished: false,
        })
    }

    /// Writes the changes of virtual mode into the project. The others are there already.
    pub async fn keep(&self, decisions: &Decisions) -> Result<Settled, ChoiceError> {
        self.virtual_files()?.make_real(decisions).await
    }

    /// Puts back what was changed for real. The changes of virtual mode are gone with [`forget`](Self::forget).
    pub async fn undo(&self, decisions: &Decisions) -> Result<Settled, ChoiceError> {
        self.attempt()?.put_back(decisions).await
    }

    /// Keeps or undoes a part of what was changed for real in one file. The rest stays open, and nothing is when there is no rest.
    pub async fn settle_part(&self, choice: PartChoice, part: Part) -> Result<(), ChoiceError> {
        self.attempt()?.settle_part(choice, part).await
    }

    /// Puts back what was changed since this point. `None` when the point is gone.
    pub async fn go_back(
        &self,
        point: PointId,
        decisions: &Decisions,
    ) -> Result<Option<Settled>, ChoiceError> {
        self.attempt()?.put_back_to(point, decisions).await
    }

    /// A run finished its work. What it changed waits for the user, however many runs follow.
    pub fn finish(&self) -> Result<(), FileError> {
        if self.virtual_files()?.is_empty() && !self.attempt()?.finish()? {
            self.forget()?;
        }
        Ok(())
    }

    /// Nothing is open any more. The project stays as it is.
    pub fn forget(&self) -> Result<(), FileError> {
        // Moved away in one step, so that a crash never leaves half of it to go on with.
        let going = self.folder.with_extension("going");
        remove_folder(&going).map_err(file_error)?;
        match fs::rename(&self.folder, &going) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(file_error(error)),
            Ok(()) => remove_folder(&going).map_err(file_error),
        }
    }

    fn first_file(&self) -> PathBuf {
        self.folder.join("first")
    }
}

fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}
