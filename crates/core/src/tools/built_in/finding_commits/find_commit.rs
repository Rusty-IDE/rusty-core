//! The tool that finds the commit that broke something.

use std::{path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    copy::{failed, full_names, Copy, Next},
    trial::{Judged, Trial},
};
use crate::{
    protocol::{
        Access, Job, JobKind, JobWork, Jobs, RunScope, Timeout, ToolName, ToolOutcome,
        WorkspacePath,
    },
    tools::{
        built_in::running::{start_job, KeptOutputs, Program},
        Commands, ToolAbout, TypedTool,
    },
};

/// How long the program may take in one commit when the model does not say.
const USUAL: Duration = Duration::from_secs(10 * 60);

/// Searches the history.
pub struct FindCommit {
    project: Arc<Path>,
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    jobs: Arc<dyn Jobs>,
}

/// What to look for, and where.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitArguments {
    /// What shows the mistake: it passes without it and fails with it. One test is best.
    run: Program,
    /// A commit, tag or branch in which it still worked.
    good: String,
    /// One in which it is broken. Leave it out for the newest commit.
    bad: Option<String>,
    /// What makes each commit ready, such as `npm ci`. The copy has only what is in Git.
    prepare: Option<Program>,
    /// Files of the project to put into every commit, such as a new test that older commits do not have.
    #[serde(default)]
    files: Vec<WorkspacePath>,
    /// A text that the program prints only because of this mistake. Commits that fail in another way are then left out.
    fails_with: Option<String>,
    /// For a mistake that shows only sometimes: how often to run it in each commit. One failure is enough.
    times: Option<u32>,
    /// When to stop the program in one commit: 600 when left out.
    time_limit_seconds: Option<u64>,
    /// Go on at once and get the result later.
    #[serde(default)]
    background: bool,
}

impl FindCommit {
    /// Searches repositories of this project with these commands.
    pub fn new(
        project: Arc<Path>,
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            project,
            commands,
            outputs,
            jobs,
        }
    }
}

#[async_trait]
impl TypedTool for FindCommit {
    type Arguments = CommitArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("find_commit".into()),
            description: "Finds the commit that broke something, when it worked in an earlier one. It tries commits between the two \
                          in a copy of the repository, so the files and the branch of the user stay as they are. 1,000 \
                          commits need about 10 tries. Changes that are not committed are not searched."
                .into(),
            access: vec![Access::ReadFiles, Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: CommitArguments, scope: &RunScope) -> ToolOutcome {
        let background = arguments.background;
        let bad = arguments.bad.unwrap_or_else(|| "HEAD".into());
        let ends = [bad, arguments.good];
        if ends
            .iter()
            .any(|end| end.is_empty() || end.starts_with('-'))
        {
            return failed("good and bad are names of commits, such as v1.2 or 3f2a91c.".into());
        }
        let longest = arguments.time_limit_seconds;
        let search = Search {
            project: self.project.clone(),
            ends,
            trial: Trial {
                commands: self.commands.clone(),
                outputs: self.outputs.clone(),
                run: arguments.run,
                prepare: arguments.prepare,
                files: arguments.files,
                fails_with: arguments.fails_with,
                times: arguments.times.unwrap_or(1).clamp(1, 1_000),
                longest: longest.map_or(USUAL, Duration::from_secs),
            },
        };
        if !background {
            return search.answer(scope).await;
        }
        let job = Job {
            label: format!(
                "find the commit between {} and {}",
                search.ends[1], search.ends[0]
            ),
            kind: JobKind::Ends,
            work: Box::new(search),
            input: None,
        };
        start_job(self.jobs.as_ref(), job, scope)
    }
}

/// The search, now or in the background.
struct Search {
    project: Arc<Path>,
    /// The commit in which it is broken, and the one in which it worked.
    ends: [String; 2],
    trial: Trial,
}

impl Search {
    async fn answer(&self, scope: &RunScope) -> ToolOutcome {
        match self.find(scope).await {
            Ok(text) => ToolOutcome::Done {
                text,
                facts: Vec::new(),
            },
            Err(ended) => ended,
        }
    }

    async fn find(&self, scope: &RunScope) -> Result<String, ToolOutcome> {
        let (folder, commands) = (&self.trial.run.folder, &self.trial.commands);
        let ends = self.ends.each_ref().map(String::as_str);
        let names = full_names(commands.as_ref(), folder, ends, scope).await?;
        let (commands, project) = (commands.clone(), self.project.clone());
        let copy = Copy::new(commands, project, (folder, &names[0]), scope).await?;
        let found = self
            .search(&copy, names.each_ref().map(String::as_str), scope)
            .await;
        copy.remove(scope).await;
        found
    }

    async fn search(
        &self,
        copy: &Copy,
        ends: [&str; 2],
        scope: &RunScope,
    ) -> Result<String, ToolOutcome> {
        let [bad, good] = &self.ends;
        self.must_be(Judged::Bad, bad, (copy, scope)).await?;
        copy.move_to(ends[1], scope).await?;
        self.must_be(Judged::Good, good, (copy, scope)).await?;
        // What programs changed would be in the way.
        copy.move_to("HEAD", scope).await?;
        let mut tried = Vec::new();
        let mut next = copy.begin(ends, scope).await?;
        loop {
            if let Next::Over(said) = next {
                let tried = tried.join("\n");
                return Ok(format!(
                    "{}\n\n{good} passes and {bad} fails. Tried between them:\n{tried}\n\nRead the change with git show, and say \
                     why it causes this before you correct it.",
                    said.trim()
                ));
            }
            let commit = copy.commit(scope).await?;
            let (judged, _) = self.trial.judge(copy, scope).await?;
            tried.push(format!("{}: {commit}", judged.word()));
            next = copy.judge(judged.word(), scope).await?;
        }
    }

    /// Fails with what the model can do when an end of the search is not as it believes.
    async fn must_be(
        &self,
        expected: Judged,
        commit: &str,
        (copy, scope): (&Copy, &RunScope),
    ) -> Result<(), ToolOutcome> {
        let (judged, text) = self.trial.judge(copy, scope).await?;
        if judged == expected {
            return Ok(());
        }
        let why = match (expected, judged) {
            (_, Judged::Unknown) => {
                "could not be judged. Either it is not ready, then use prepare, or it fails in another way than fails_with says"
            }
            (Judged::Bad, _) => {
                "passes, so no commit broke it. Look at changes that are not committed, and at what the copy does not have: \
                 settings, data and files that Git ignores"
            }
            _ => {
                "fails too. Take an older commit in which it worked. When there is none, it never worked, or something \
                 outside the repository has changed"
            }
        };
        Err(failed(format!("{commit} {why}. It printed:\n{text}")))
    }
}

#[async_trait]
impl JobWork for Search {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        self.answer(scope).await
    }
}
