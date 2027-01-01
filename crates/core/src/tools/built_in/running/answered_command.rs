//! Runs a command and writes what the model reads about it.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;

use super::{shown_output::shown_output, KeptOutputs};
use crate::{
    protocol::{Command, CommandLimits, Fact, JobWork, RunScope, ToolOutcome, ToolProblem},
    tools::{CommandEnd, CommandError, CommandResult, Commands, Talk},
};

/// How long a proof may take. It can be a whole build with its tests.
pub(in super::super) const PROOF_LIMITS: CommandLimits = CommandLimits {
    total: Duration::from_secs(30 * 60),
    quiet: Some(Duration::from_secs(10 * 60)),
};

/// A command, and what is needed to run it and to answer. The answer is the same now and in the background.
pub(in super::super) struct AnsweredCommand {
    pub command: Command,
    pub commands: Arc<dyn Commands>,
    pub outputs: Arc<KeptOutputs>,
}

#[async_trait]
impl JobWork for AnsweredCommand {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        self.answer(scope).await
    }
}

impl AnsweredCommand {
    /// Runs the command until it ends.
    pub async fn answer(&self, scope: &RunScope) -> ToolOutcome {
        let result = self.commands.run(self.command.clone(), scope).await;
        self.outcome(result, scope)
    }

    /// Runs a command that proves something. The fact when it passed. Otherwise `explained` gets its name and how it ended, and says
    /// what the model reads.
    pub async fn must_pass(
        &self,
        explained: impl Fn(&str, &str) -> String,
        scope: &RunScope,
    ) -> Result<Fact, ToolOutcome> {
        let name = self.name();
        let outcome = self.answer(scope).await;
        let passed = Fact::CommandRan {
            command: name.clone(),
            exit: Some(0),
        };
        if outcome.facts().contains(&passed) {
            return Ok(passed);
        }
        Err(match outcome {
            ToolOutcome::Done { text, facts } => ToolOutcome::Failed {
                problem: ToolProblem::WorkFailed,
                text: explained(&name, &text),
                facts,
            },
            ToolOutcome::Failed {
                problem,
                text,
                facts,
            } => ToolOutcome::Failed {
                problem,
                text: explained(&name, &text),
                facts,
            },
            stopped @ ToolOutcome::Stopped { .. } => stopped,
        })
    }

    /// The same for a command that gets lines while it runs.
    pub async fn talk(&self, talk: Talk, scope: &RunScope) -> ToolOutcome {
        let result = self.commands.talk(self.command.clone(), talk, scope).await;
        self.outcome(result, scope)
    }

    fn outcome(
        &self,
        result: Result<CommandResult, CommandError>,
        scope: &RunScope,
    ) -> ToolOutcome {
        match result {
            Ok(result) => self.ended(&result, scope),
            Err(error) => did_not_run(error),
        }
    }

    fn ended(&self, result: &CommandResult, scope: &RunScope) -> ToolOutcome {
        let text = format!(
            "{}\n{}",
            how_it_ended(result.end),
            shown_output(&self.command, result, &self.outputs, scope)
        );
        let ran = |exit| Fact::CommandRan {
            command: self.name(),
            exit,
        };
        let problem = match result.end {
            CommandEnd::Exited(code) => {
                let facts = vec![ran(Some(code))];
                return ToolOutcome::Done { text, facts };
            }
            CommandEnd::Killed => ToolProblem::WorkFailed,
            CommandEnd::TookTooLong | CommandEnd::WentQuiet => ToolProblem::TimedOut,
        };
        ToolOutcome::Failed {
            problem,
            text,
            facts: vec![ran(None)],
        }
    }

    /// The command in one line, for people and models.
    pub fn name(&self) -> String {
        self.command.in_one_line()
    }
}

fn how_it_ended(end: CommandEnd) -> String {
    match end {
        CommandEnd::Exited(code) => format!("exit code {code}"),
        CommandEnd::Killed => "Something outside stopped the command, so it did not finish.".into(),
        CommandEnd::TookTooLong => {
            "The command reached its time limit and was stopped, so it did not finish. Do less at once, or give it more \
             time, in the background if it is slow. It printed until then:"
                .into()
        }
        CommandEnd::WentQuiet => {
            "The command printed nothing for a long time and was stopped as hung. Find out what it waited for before you \
             run it again. It printed until then:"
                .into()
        }
    }
}

/// What the model reads when a command did not run.
pub(in super::super) fn did_not_run(error: CommandError) -> ToolOutcome {
    let (problem, text) = match error {
        CommandError::Cancelled => return ToolOutcome::Stopped { facts: Vec::new() },
        CommandError::Refused(why) => {
            let why = why.map_or_else(String::new, |why| format!(": {}", why.0));
            let text = format!(
                "The command was refused{why}. Do not try to reach the same in another way."
            );
            (ToolProblem::Refused, text)
        }
        CommandError::DidNotStart(why) => {
            let text = format!(
                "The command could not start: {why}. Check that the folder exists, and that program is only the name of \
                 the program and everything after it is in arguments."
            );
            (ToolProblem::BadArguments, text)
        }
    };
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
