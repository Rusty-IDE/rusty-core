//! A copy of a repository that can be moved from commit to commit.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    protocol::{Command, CommandLimits, RunScope, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{built_in::running::did_not_run, CommandEnd, Commands, COPIES},
};

/// How long Git may take for one step. A large repository takes a while to write its files.
const GIT: CommandLimits = CommandLimits {
    total: Duration::from_secs(10 * 60),
    quiet: None,
};

/// A copy this old was left behind.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// The copy.
pub(super) struct Copy {
    commands: Arc<dyn Commands>,
    project: Arc<Path>,
    /// Where it is.
    folder: WorkspacePath,
    /// The folder the program runs in, counted from the repository.
    inside: PathBuf,
}

/// Where the search is after a commit was judged.
pub(super) enum Next {
    /// The copy is at the next commit.
    Try,
    /// It is over, and this is what Git says.
    Over(String),
}

impl Copy {
    /// Copies the repository that holds `folder`, as it is at `commit`.
    pub async fn new(
        commands: Arc<dyn Commands>,
        project: Arc<Path>,
        (folder, commit): (&WorkspacePath, &str),
        scope: &RunScope,
    ) -> Result<Self, ToolOutcome> {
        let start = project.join(folder.as_str());
        let repository = start.ancestors().find(|at| at.join(".git").exists());
        let inside = repository.and_then(|repository| start.strip_prefix(repository).ok());
        let inside = inside.ok_or_else(|| failed("The folder is in no Git repository.".into()))?;
        let place = make_place(&project).map_err(|error| {
            failed(format!(
                "There is no place for a copy of the project: {error}"
            ))
        })?;
        let path = project.join(place.as_str());
        let path = path.to_string_lossy();
        let add = ["worktree", "add", "--detach", &path, commit];
        git(commands.as_ref(), folder, &add, scope).await?;
        Ok(Self {
            inside: inside.components().collect(),
            commands,
            project,
            folder: place,
        })
    }

    /// The folder of the copy that stands for `folder` of the project.
    pub fn inside(&self) -> Option<WorkspacePath> {
        self.folder.join(self.inside.to_str()?).ok()
    }

    /// Puts these files of the project into the copy. They count from the workspace.
    pub fn put(&self, files: &[WorkspacePath], folder: &WorkspacePath) -> io::Result<()> {
        // The repository can be a folder of the workspace, or the other way round.
        let start = self.project.join(folder.as_str());
        let up = self.inside.components().count();
        let repository = start.ancestors().nth(up).unwrap_or(&start);
        for file in files {
            let from = self.project.join(file.as_str());
            let inside = from.strip_prefix(repository);
            let inside = inside.map_err(|_| io::Error::other("it is in another repository"))?;
            let to = self.project.join(self.folder.as_str()).join(inside);
            fs::create_dir_all(to.parent().unwrap_or(&to))?;
            fs::copy(from, to)?;
        }
        Ok(())
    }

    /// Moves it to a commit, and forgets what programs changed in it.
    pub async fn move_to(&self, commit: &str, scope: &RunScope) -> Result<(), ToolOutcome> {
        let arguments = ["checkout", "--force", "--detach", commit];
        self.git(&arguments, scope).await.map(drop)
    }

    /// Begins to search between these two, and moves to the first commit to try.
    pub async fn begin(
        &self,
        [bad, good]: [&str; 2],
        scope: &RunScope,
    ) -> Result<Next, ToolOutcome> {
        let said = self.git(&["bisect", "start", bad, good], scope).await?;
        Ok(next(said))
    }

    /// Tells Git how the commit is, `good`, `bad` or `skip`, and moves to the next one.
    pub async fn judge(&self, word: &str, scope: &RunScope) -> Result<Next, ToolOutcome> {
        // What programs changed would be in the way.
        self.move_to("HEAD", scope).await?;
        let arguments = ["bisect", word];
        let said = run_git(self.commands.as_ref(), &self.folder, &arguments, scope).await?;
        Ok(match said {
            Ok(said) => next(said),
            // It is over when all that is left was skipped.
            Err(said) => Next::Over(said),
        })
    }

    /// The commit it is at, in one line.
    pub async fn commit(&self, scope: &RunScope) -> Result<String, ToolOutcome> {
        let arguments = ["log", "-1", "--format=%h %s (%an, %as)"];
        let said = self.git(&arguments, scope).await?;
        Ok(said.trim().into())
    }

    /// Removes it, also when the run was stopped.
    pub async fn remove(self, scope: &RunScope) {
        let scope = RunScope {
            cancel: CancellationToken::new(),
            ..scope.clone()
        };
        let arguments = ["worktree", "remove", "--force", "."];
        // What is left then is removed a day later.
        self.git(&arguments, &scope).await.ok();
    }

    async fn git(&self, arguments: &[&str], scope: &RunScope) -> Result<String, ToolOutcome> {
        git(self.commands.as_ref(), &self.folder, arguments, scope).await
    }
}

/// A commit that Git names alone at the start of a line is the answer. This holds for every language Git speaks.
fn next(said: String) -> Next {
    let names_commit = |line: &str| {
        let first = line.split(' ').next().unwrap_or_default();
        first.len() >= 40 && first.chars().all(|letter| letter.is_ascii_hexdigit())
    };
    if said.lines().any(names_commit) {
        Next::Over(said)
    } else {
        Next::Try
    }
}

/// The full names of two commits. `HEAD` would be another one in the copy.
pub(super) async fn full_names(
    commands: &dyn Commands,
    folder: &WorkspacePath,
    [bad, good]: [&str; 2],
    scope: &RunScope,
) -> Result<[String; 2], ToolOutcome> {
    let [bad, good] = [bad, good].map(|name| format!("{name}^{{commit}}"));
    let said = git(commands, folder, &["rev-parse", &bad, &good], scope).await?;
    let mut names = said.lines().map(Into::into);
    let both = names.next().zip(names.next());
    let (bad, good) = both.ok_or_else(|| failed(format!("Git does not know both:\n{said}")))?;
    Ok([bad, good])
}

/// A path for a new copy. Removes copies that were left behind.
fn make_place(project: &Path) -> io::Result<WorkspacePath> {
    let copies = project.join(COPIES);
    fs::create_dir_all(&copies)?;
    fs::write(copies.join(".gitignore"), "*\n")?;
    for copy in fs::read_dir(&copies)?.flatten() {
        let changed = copy.metadata().and_then(|about| about.modified());
        let age = changed.map(|changed| SystemTime::now().duration_since(changed));
        if matches!(age, Ok(Ok(age)) if age > LEFT_BEHIND) && copy.path().is_dir() {
            fs::remove_dir_all(copy.path())?;
        }
    }
    let name = format!("{COPIES}/{}", Uuid::new_v4().simple());
    WorkspacePath::new(name).map_err(io::Error::other)
}

async fn git(
    commands: &dyn Commands,
    folder: &WorkspacePath,
    arguments: &[&str],
    scope: &RunScope,
) -> Result<String, ToolOutcome> {
    let said = run_git(commands, folder, arguments, scope).await?;
    said.map_err(|said| failed(format!("git {} failed:\n{said}", arguments.join(" "))))
}

/// What Git prints, `Err` when it was not content. The outer `Err` is for a command that did not run.
async fn run_git(
    commands: &dyn Commands,
    folder: &WorkspacePath,
    arguments: &[&str],
    scope: &RunScope,
) -> Result<Result<String, String>, ToolOutcome> {
    let command = Command {
        program: "git".into(),
        arguments: arguments.iter().map(|word| (*word).into()).collect(),
        folder: folder.clone(),
        limits: Some(GIT),
    };
    let result = commands.run(command, scope).await.map_err(did_not_run)?;
    Ok(if result.end == CommandEnd::Exited(0) {
        Ok(result.output)
    } else {
        Err(result.output)
    })
}

pub(super) fn failed(text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::WorkFailed,
        text,
        facts: Vec::new(),
    }
}
