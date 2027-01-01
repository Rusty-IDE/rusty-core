//! Writes what the model reads about a check.

use super::{
    errors::{Problem, TestCount},
    projects::{Check, CheckKind, Chosen},
};
use crate::protocol::{CheckRanResult, Fact, ToolOutcome, ToolProblem, WorkspacePath};

/// The most errors that are listed. After these the model has enough to do, and the rest often follows from them.
const MOST: usize = 20;

/// The most characters of an error.
const LONGEST: usize = 300;

/// How one command of a check ended.
pub enum Ended {
    /// It found nothing wrong. Holds what it printed when that matters.
    Passed(Option<TestCount>, String),
    /// It found something wrong, with this exit code. Holds what.
    Failed(i32, Option<TestCount>, String),
    /// No test is the one that was asked for.
    NoTestFits,
    /// It says nothing about the code. Holds why.
    DidNotRun(ToolProblem, String),
}

/// How a check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Passed,
    Failed,
    DidNotRun(ToolProblem),
    Stopped,
}

/// The answer to a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    verdict: Verdict,
    /// What the model reads. Its first word is the verdict.
    pub text: String,
    /// What happened.
    pub facts: Vec<Fact>,
}

impl Report {
    /// Puts the commands together. One that failed decides, then one that did not run.
    pub fn new(chosen: &Chosen, commands: &[(&Check, Ended)], facts: Vec<Fact>) -> Self {
        let failed = commands
            .iter()
            .any(|(_, ended)| matches!(ended, Ended::Failed(..)));
        let passed = commands
            .iter()
            .any(|(_, ended)| matches!(ended, Ended::Passed(..)));
        let problem = commands.iter().find_map(|(_, ended)| match ended {
            Ended::DidNotRun(problem, _) => Some(*problem),
            Ended::Passed(..) | Ended::Failed(..) | Ended::NoTestFits => None,
        });
        let (verdict, word) = match problem {
            _ if failed => (Verdict::Failed, "FAILED"),
            None if passed && !chosen.kind.finds_out() => (Verdict::Passed, "DONE"),
            None if passed => (Verdict::Passed, "PASSED"),
            problem => {
                let problem = problem.unwrap_or(ToolProblem::BadArguments);
                (Verdict::DidNotRun(problem), "DID NOT RUN")
            }
        };
        let title = format!(
            "{word}: {} in {}",
            chosen.kind.name(),
            shown_folder(&chosen.project)
        );
        let commands = commands
            .iter()
            .map(|(check, ended)| line(&chosen.project, check, ended));
        let next = after_changes(chosen.kind);
        let lines: Vec<_> = std::iter::once(title)
            .chain(commands)
            .chain(next.map(Into::into))
            .collect();
        Self {
            verdict,
            text: lines.join("\n"),
            facts,
        }
    }

    /// The user or the app stopped it.
    pub fn stopped(facts: Vec<Fact>) -> Self {
        Self {
            verdict: Verdict::Stopped,
            text: String::new(),
            facts,
        }
    }

    /// Adds a fact when the check says something about the code.
    pub fn with_fact(mut self, fact: impl FnOnce(CheckRanResult) -> Fact) -> Self {
        let result = match self.verdict {
            Verdict::Passed => CheckRanResult::Passed,
            Verdict::Failed => CheckRanResult::Failed,
            Verdict::DidNotRun(_) | Verdict::Stopped => return self,
        };
        self.facts.push(fact(result));
        self
    }

    /// Whether it was stopped.
    pub fn is_stopped(&self) -> bool {
        self.verdict == Verdict::Stopped
    }

    /// Why it did not run, when it did not.
    pub fn did_not_run(&self) -> Option<ToolProblem> {
        match self.verdict {
            Verdict::DidNotRun(problem) => Some(problem),
            Verdict::Passed | Verdict::Failed | Verdict::Stopped => None,
        }
    }

    /// The answer of a tool. A check that found errors did its work.
    pub fn outcome(self) -> ToolOutcome {
        let Self { text, facts, .. } = self;
        match self.verdict {
            Verdict::Passed | Verdict::Failed => ToolOutcome::Done { text, facts },
            Verdict::DidNotRun(problem) => ToolOutcome::Failed {
                problem,
                text,
                facts,
            },
            Verdict::Stopped => ToolOutcome::Stopped { facts },
        }
    }
}

/// What to keep in mind after files were changed.
fn after_changes(kind: CheckKind) -> Option<&'static str> {
    match kind {
        CheckKind::FixLint => Some(
            "Files may have changed, so read them again before you edit them. Run lint to see what is left, and the tests, \
             because a correction can change what the code does.",
        ),
        CheckKind::FixFormat => {
            Some("Files may have changed, so read them again before you edit them.")
        }
        CheckKind::Compile
        | CheckKind::Lint
        | CheckKind::Test
        | CheckKind::Build
        | CheckKind::Format
        | CheckKind::Install => None,
    }
}

/// One command, how it ended and what it found.
fn line(project: &WorkspacePath, check: &Check, ended: &Ended) -> String {
    let mut command = check.line();
    if check.folder != *project {
        command += &format!(" in {}", shown_folder(&check.folder));
    }
    let (how, details) = match ended {
        Ended::Passed(count, details) => {
            let count = count.map_or_else(String::new, |count| format!(", {} tests", count.ran));
            (format!("passed{count}"), details.as_str())
        }
        Ended::Failed(code, count, details) => {
            let count = count.filter(|count| count.ran > 0);
            let count = count.map_or_else(String::new, |count| {
                format!(", {} of {} tests failed", count.failed, count.ran)
            });
            (format!("exit code {code}{count}"), details.as_str())
        }
        Ended::NoTestFits => ("no test has this name or file".into(), ""),
        Ended::DidNotRun(_, why) => (why.clone(), ""),
    };
    let details = if details.is_empty() {
        String::new()
    } else {
        format!("\n{details}")
    };
    format!("{command}: {how}{details}")
}

/// The workspace folder has no name that the model knows.
pub fn shown_folder(folder: &WorkspacePath) -> &str {
    match folder.as_str() {
        "." => "the workspace folder",
        folder => folder,
    }
}

/// The problems as a list. Errors come before warnings, and among them those in the changed files.
pub fn listed(mut problems: Vec<(WorkspacePath, Problem)>, changed: &[WorkspacePath]) -> String {
    problems.sort_by_key(|(path, problem)| (problem.is_warning, !changed.contains(path)));
    let shown = problems.iter().take(MOST).map(|(path, problem)| {
        let line = problem
            .line
            .map_or_else(String::new, |line| format!(":{line}"));
        let message: String = problem.message.chars().take(LONGEST).collect();
        let warning = if problem.is_warning && !message.starts_with("warning") {
            "warning: "
        } else {
            ""
        };
        format!("- {}{line}: {warning}{message}", path.as_str())
    });
    let mut lines: Vec<_> = shown.collect();
    if problems.len() > MOST {
        lines.push(format!("- and {} more", problems.len() - MOST));
    }
    lines.join("\n")
}
