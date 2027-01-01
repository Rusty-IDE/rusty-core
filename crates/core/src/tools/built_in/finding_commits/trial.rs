//! Whether the mistake is in a commit.

use std::{sync::Arc, time::Duration};

use super::copy::{failed, Copy};
use crate::{
    protocol::{CommandLimits, Fact, RunScope, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{
        built_in::running::{AnsweredCommand, KeptOutputs, Program, PROOF_LIMITS},
        Commands,
    },
};

/// What shows the mistake.
pub(super) struct Trial {
    pub commands: Arc<dyn Commands>,
    pub outputs: Arc<KeptOutputs>,
    /// Passes without the mistake.
    pub run: Program,
    /// Makes each commit ready.
    pub prepare: Option<Program>,
    /// Put into each commit.
    pub files: Vec<WorkspacePath>,
    /// What the mistake prints.
    pub fails_with: Option<String>,
    pub times: u32,
    pub longest: Duration,
}

/// How a commit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Judged {
    Good,
    Bad,
    /// It cannot be told, such as when the commit does not build.
    Unknown,
}

impl Judged {
    /// The word of Git.
    pub fn word(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Bad => "bad",
            Self::Unknown => "skip",
        }
    }
}

impl Trial {
    /// Judges the commit the copy is at. The text is what the program printed.
    pub async fn judge(
        &self,
        copy: &Copy,
        scope: &RunScope,
    ) -> Result<(Judged, String), ToolOutcome> {
        copy.put(&self.files, &self.run.folder)
            .map_err(|error| failed(format!("A file could not be put into the copy: {error}")))?;
        if let Some(prepare) = &self.prepare {
            let (ready, text) = self.ran(prepare, PROOF_LIMITS, (copy, scope)).await?;
            if !ready {
                return Ok((Judged::Unknown, text));
            }
        }
        let limits = CommandLimits {
            total: self.longest,
            quiet: None,
        };
        let mut last = String::new();
        for _ in 0..self.times {
            let (passed, text) = self.ran(&self.run, limits, (copy, scope)).await?;
            if !passed {
                let fits = |expected: &String| text.contains(expected.as_str());
                let is_it = self.fails_with.as_ref().is_none_or(fits);
                let judged = if is_it { Judged::Bad } else { Judged::Unknown };
                return Ok((judged, text));
            }
            last = text;
        }
        Ok((Judged::Good, last))
    }

    /// Whether a program passes in the copy, and what it printed.
    async fn ran(
        &self,
        program: &Program,
        limits: CommandLimits,
        (copy, scope): (&Copy, &RunScope),
    ) -> Result<(bool, String), ToolOutcome> {
        let mut command = program.clone().command(Some(limits));
        let folder = copy.inside();
        command.folder = folder.ok_or_else(|| failed("The folder has a strange name.".into()))?;
        let command = AnsweredCommand {
            command,
            commands: self.commands.clone(),
            outputs: self.outputs.clone(),
        };
        let outcome = command.answer(scope).await;
        let passed = Fact::CommandRan {
            command: command.name(),
            exit: Some(0),
        };
        let passed = outcome.facts().contains(&passed);
        match outcome {
            ToolOutcome::Done { text, .. } => Ok((passed, text)),
            // An old commit may not have the folder or the program yet.
            ToolOutcome::Failed {
                problem: ToolProblem::BadArguments | ToolProblem::TimedOut | ToolProblem::WorkFailed,
                text,
                ..
            } => Ok((false, text)),
            ended @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => Err(ended),
        }
    }
}
