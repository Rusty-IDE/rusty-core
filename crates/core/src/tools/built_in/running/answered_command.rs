//! Runs a command and writes what the model reads about it.

use std::sync::Arc;

use async_trait::async_trait;

use super::{shown_output::shown_output, KeptOutputs};
use crate::{
    protocol::{Command, Fact, JobWork, RunScope, ToolOutcome, ToolProblem},
    tools::{CommandEnd, CommandError, CommandResult, Commands},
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
        match self.commands.run(self.command.clone(), scope).await {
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
