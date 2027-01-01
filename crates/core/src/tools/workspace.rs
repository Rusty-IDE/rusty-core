//! The files and commands the tools of one run work with.

use std::{env, ffi::OsString, path::Path, sync::Arc};

use super::{
    AskingBrowser, AskingCommands, AskingDesktop, AskingFiles, Attempt, Browser, ChatChanges,
    Chrome, Commands, Desktop, DiskFiles, FileError, Files, Libraries, LocalCommands, OpenChanges,
    RecordingCommands, RecordingFiles, VirtualFiles, WithLibraries,
};
use crate::protocol::{Approver, ConversationId, EntryNumber, Mode};

/// Where open changes are, one folder for each chat. Git ignores it, because the chats are there too.
const CHANGES: &str = ".rusty/chats/changes";

/// Where the tools of one run work.
#[derive(Clone)]
pub struct Workspace {
    /// Its full path. Only to recognise files in what programs print; tools reach them through `files`.
    pub folder: Arc<Path>,
    /// Its files.
    pub files: Arc<dyn Files>,
    /// Its commands. `None` when the run may not run any, such as in virtual mode, where they would use the real
    /// files. A tool that can work without them then does.
    pub commands: Option<Arc<dyn Commands>>,
    /// A browser for pages on this computer. `None` when none is installed, or the run may not run commands.
    pub browser: Option<Arc<dyn Browser>>,
    /// The windows of desktop apps. `None` when the app around the core has none to give, or the run may not run commands.
    pub desktop: Option<Arc<dyn Desktop>>,
    /// Where commands look for programs, see [`LocalCommands::new`].
    pub search_path: Option<OsString>,
    /// What was changed since the work began.
    pub changes: OpenChanges,
}

/// The folder of a project. All its runs share one, so that their changes and builds take turns.
///
/// What a tool does goes through three layers: ask the user, keep the original, and only then change the disk.
/// In virtual mode the changes are saved beside the chat instead, and no command can run.
pub struct WorkspaceFolder {
    folder: Arc<Path>,
    files: DiskFiles,
    libraries: Arc<Libraries>,
    commands: Arc<LocalCommands>,
    desktop: Option<Arc<dyn Desktop>>,
}

impl WorkspaceFolder {
    /// `search_path` is where programs are looked for, see [`LocalCommands::new`].
    pub fn new(folder: &Path, search_path: Option<OsString>) -> Result<Self, WorkspaceError> {
        let files = DiskFiles::new(folder)?;
        // Programs print the real path, also when the project was opened through a link.
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.into());
        let home = env::home_dir().unwrap_or_default();
        Ok(Self {
            libraries: Arc::new(Libraries::new(files.clone(), home, |name| {
                env::var_os(name)
            })),
            commands: Arc::new(LocalCommands::new(folder.clone(), search_path)),
            files,
            folder: folder.into(),
            desktop: None,
        })
    }

    /// Lets runs use the windows of the apps they start, through this. Optional. The user is asked before the mouse is used.
    pub fn desktop(mut self, desktop: Arc<dyn Desktop>) -> Self {
        self.desktop = Some(desktop);
        self
    }

    /// Where the project is.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The workspace for a run. `first` is the entry the run will add first. When earlier work of the chat is still open,
    /// the run goes on with that.
    ///
    /// Refuses a run in virtual mode after one that changed files for real, and the other way round. The user has to decide
    /// about the open changes first, because both kinds together could not be undone in a way anyone understands.
    pub fn open(
        &self,
        conversation: ConversationId,
        first: EntryNumber,
        mode: Mode,
        approver: Arc<dyn Approver>,
    ) -> Result<Workspace, WorkspaceError> {
        let (attempt, virtual_files) = self.begin(conversation, first)?;
        let folder = self.folder.clone();
        let search_path = self.commands.search_path();
        match mode {
            Mode::Virtual if attempt.is_untouched() => Ok(Workspace {
                folder,
                files: self.with_libraries(virtual_files.clone()),
                commands: None,
                browser: None,
                desktop: None,
                search_path,
                changes: OpenChanges::Drafts(virtual_files),
            }),
            Mode::Virtual => Err(problem(
                "changes of this chat wait for you; keep or undo them before you use virtual mode",
            )),
            Mode::Execute | Mode::Plan if !virtual_files.is_empty() => Err(problem(
                "changes of virtual mode wait for you; keep or undo them before you leave virtual mode",
            )),
            Mode::Execute | Mode::Plan => {
                attempt.go_on()?;
                let files = RecordingFiles::new(Arc::new(self.files.clone()), attempt.clone());
                let commands = RecordingCommands::new(self.commands.clone(), attempt.clone());
                Ok(Workspace {
                    folder,
                    files: self.with_libraries(AskingFiles::new(Arc::new(files), approver.clone())),
                    commands: Some(Arc::new(AskingCommands::new(Arc::new(commands), approver.clone()))),
                    browser: Chrome::installed().map(|chrome| {
                        let asking = AskingBrowser::new(Arc::new(chrome), approver.clone());
                        Arc::new(asking) as Arc<dyn Browser>
                    }),
                    desktop: self.desktop.clone().map(|desktop| {
                        Arc::new(AskingDesktop::new(desktop, approver)) as Arc<dyn Desktop>
                    }),
                    search_path,
                    changes: OpenChanges::Real(attempt),
                })
            }
        }
    }

    fn begin(
        &self,
        conversation: ConversationId,
        first: EntryNumber,
    ) -> Result<(Attempt, VirtualFiles), FileError> {
        let changes = self.changes(conversation);
        changes.begin(first)?;
        Ok((changes.attempt()?, changes.virtual_files()?))
    }

    fn with_libraries(&self, files: impl Files + 'static) -> Arc<dyn Files> {
        Arc::new(WithLibraries::new(Arc::new(files), self.libraries.clone()))
    }

    /// A program that works in the project, not started yet. Only for MCP servers, which the user set up: nobody is asked
    /// before it starts.
    pub(crate) fn program(&self, program: &str, arguments: &[String]) -> tokio::process::Command {
        self.commands.program(program, arguments)
    }

    /// The changes of a chat that the user can still keep or undo.
    pub fn changes(&self, conversation: ConversationId) -> ChatChanges {
        ChatChanges::new(&self.folder.join(CHANGES), conversation, self.files.clone())
    }
}

/// The workspace could not be opened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the workspace cannot be opened: {problem}")]
pub struct WorkspaceError {
    /// What went wrong.
    pub problem: String,
}

impl From<FileError> for WorkspaceError {
    fn from(error: FileError) -> Self {
        let problem = error.to_string();
        Self { problem }
    }
}

fn problem(text: &str) -> WorkspaceError {
    WorkspaceError {
        problem: text.into(),
    }
}
