//! Runs the commands of a check and decides whether it passed.

use std::{path::Path, sync::Arc, time::Duration};

use super::{
    errors::{in_project, problems, test_count, Printed},
    projects::{Check, CheckKind, Chosen},
    report::{listed, Ended, Report},
};
use crate::{
    protocol::{
        CheckCovers, Command, CommandLimits, Fact, Reason, RunScope, ToolProblem, WorkspacePath,
    },
    tools::{
        built_in::running::{as_on_screen, shorten, shown_output, KeptOutputs},
        CommandEnd, CommandError, CommandResult, Commands, Files, Workspace,
    },
};

/// When a check is stopped. Builds that print only errors are silent for minutes.
pub const USUAL: CommandLimits = CommandLimits {
    total: Duration::from_secs(30 * 60),
    quiet: Some(Duration::from_secs(10 * 60)),
};

/// Output up to this many bytes is shown and not read for errors, so that nothing can be missed.
const SHORT: usize = 2_000;

/// Runs checks. Cheap to copy.
#[derive(Clone)]
pub struct RunChecks {
    files: Arc<dyn Files>,
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    folder: Arc<Path>,
}

/// What to run, and how.
pub struct WantedCheck {
    /// The checks.
    pub chosen: Chosen,
    /// Files whose errors come first.
    pub changed: Vec<WorkspacePath>,
    /// When to stop each command.
    pub limits: CommandLimits,
}

impl RunChecks {
    /// Runs checks in this workspace. `None` when it has no commands.
    pub fn new(workspace: &Workspace, outputs: &Arc<KeptOutputs>) -> Option<Self> {
        Some(Self {
            files: workspace.files.clone(),
            commands: workspace.commands.clone()?,
            outputs: outputs.clone(),
            folder: workspace.folder.clone(),
        })
    }

    /// Runs every command, also after one failed, so that the model sees all problems at once.
    pub async fn run(&self, wanted: &WantedCheck, scope: &RunScope) -> Report {
        let chosen = &wanted.chosen;
        let mut facts = Vec::new();
        let mut parts = Vec::new();
        for check in &chosen.checks {
            let command = check.command(wanted.limits);
            let result = self.commands.run(command.clone(), scope).await;
            if let Ok(result) = &result {
                facts.push(Fact::CommandRan {
                    command: command.in_one_line(),
                    exit: exit_code(result.end),
                });
            }
            let ended = match result {
                Ok(result) => self.read(check, &result, wanted, scope).await,
                Err(CommandError::Cancelled) => return Report::stopped(facts),
                Err(CommandError::Refused(why)) => refused(why),
                Err(CommandError::DidNotStart(why)) => Ended::DidNotRun(
                    ToolProblem::WorkFailed,
                    format!("it could not start: {why}. {MISSING}"),
                ),
            };
            parts.push((check, ended));
        }
        let report = Report::new(chosen, &parts, facts);
        if !chosen.kind.finds_out() {
            return report;
        }
        report.with_fact(|result| Fact::CheckRan {
            name: chosen.kind.name().into(),
            project: chosen.project.clone(),
            result,
            covers: chosen.covers,
        })
    }

    /// What the end of a command means for the check.
    async fn read(
        &self,
        check: &Check,
        result: &CommandResult,
        wanted: &WantedCheck,
        scope: &RunScope,
    ) -> Ended {
        let output = as_on_screen(&result.output);
        let count = (check.kind == CheckKind::Test)
            .then(|| test_count(&output))
            .flatten();
        let ran_nothing = count.is_some_and(|count| count.ran == 0);
        let command = check.command(wanted.limits);
        let code = match result.end {
            CommandEnd::Exited(code) => code,
            end @ (CommandEnd::Killed | CommandEnd::TookTooLong | CommandEnd::WentQuiet) => {
                let shown = shown_output(&command, result, &self.outputs, scope);
                return Ended::DidNotRun(problem_of(end), format!("{}\n{shown}", why_stopped(end)));
            }
        };
        if ran_nothing && wanted.chosen.covers == CheckCovers::Part {
            return Ended::NoTestFits;
        }
        if code == 0 {
            let details = if may_matter(check.kind) && !output.trim().is_empty() {
                self.details(check, result, wanted, scope).await
            } else {
                String::new()
            };
            return Ended::Passed(count, details);
        }
        let details = self.details(check, result, wanted, scope).await;
        if is_missing_program(code, &output) {
            let why = format!("a program it needs is missing. {MISSING}\n{details}");
            return Ended::DidNotRun(ToolProblem::WorkFailed, why);
        }
        Ended::Failed(code, count, details)
    }

    /// The output when it is short, or else the errors in it. Never both, because the errors are part of the output.
    async fn details(
        &self,
        check: &Check,
        result: &CommandResult,
        wanted: &WantedCheck,
        scope: &RunScope,
    ) -> String {
        let command: Command = check.command(wanted.limits);
        let output = as_on_screen(&result.output);
        if shorten(&command, &output).len() > SHORT {
            let printed = Printed {
                workspace: &self.folder,
                folder: &check.folder,
            };
            let problems = in_project(problems(&output), printed, self.files.as_ref()).await;
            if !problems.is_empty() {
                let number = self
                    .outputs
                    .keep(scope.conversation, command.in_one_line(), &output);
                let list = listed(problems, &wanted.changed);
                return format!("{list}\n[read_output {number} has all of it]");
            }
        }
        shown_output(&command, result, &self.outputs, scope)
    }
}

/// Whether what it printed is worth reading after it ended well: warnings, or what was changed.
fn may_matter(kind: CheckKind) -> bool {
    kind == CheckKind::Lint || !kind.finds_out()
}

/// What to do about a missing program.
const MISSING: &str =
    "Install what the project needs, with run_check and the check install or with its package manager. Changing code does not \
                       help";

fn exit_code(end: CommandEnd) -> Option<i32> {
    match end {
        CommandEnd::Exited(code) => Some(code),
        CommandEnd::Killed | CommandEnd::TookTooLong | CommandEnd::WentQuiet => None,
    }
}

fn problem_of(end: CommandEnd) -> ToolProblem {
    match end {
        CommandEnd::TookTooLong | CommandEnd::WentQuiet => ToolProblem::TimedOut,
        CommandEnd::Exited(_) | CommandEnd::Killed => ToolProblem::WorkFailed,
    }
}

fn why_stopped(end: CommandEnd) -> &'static str {
    match end {
        CommandEnd::TookTooLong => "it reached its time limit and was stopped. It printed:",
        CommandEnd::WentQuiet => {
            "it printed nothing for a long time and was stopped as hung. Find out what it waited for. It printed:"
        }
        CommandEnd::Exited(_) | CommandEnd::Killed => {
            "something outside stopped it. It printed until then:"
        }
    }
}

/// Whether the check could not work because a program is not installed. Shells say it with exit code 127.
fn is_missing_program(code: i32, output: &str) -> bool {
    let says_it = |line: &str| {
        let python = line.contains("python") && line.contains(": No module named ");
        python
            || line.starts_with("error: no such command: ")
            || line.contains("is not recognized as an internal or external command")
    };
    // A project that prints this somewhere in a long output most likely has another problem.
    code == 127 || output.lines().take(3).any(says_it)
}

fn refused(why: Option<Reason>) -> Ended {
    let why = why.map_or_else(String::new, |why| format!(": {}", why.0));
    Ended::DidNotRun(
        ToolProblem::Refused,
        format!("refused{why}. Do not try to reach the same in another way"),
    )
}
