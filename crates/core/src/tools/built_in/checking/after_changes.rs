//! The quick check after files changed.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    projects::{
        checks_of_file, exists, find_projects, only_test, Check, CheckKind, Chosen, Project,
        WantedTest,
    },
    report::Report,
    run_checks::{RunChecks, WantedCheck},
};
use crate::{
    protocol::{Access, CheckCovers, CommandLimits, Fact, RunScope, ToolProblem, WorkspacePath},
    tools::Files,
};

/// Longer than this nobody wants to wait after each change. Of 600 compile checks, 599 were faster.
const LIMITS: CommandLimits = CommandLimits {
    total: Duration::from_secs(2 * 60),
    quiet: None,
};

/// What to check, the best first. A project that is not compiled often still has a build or lint rules.
const QUICK: &[CheckKind] = &[CheckKind::Compile, CheckKind::Build, CheckKind::Lint];

/// The most commands after one change.
const MOST: usize = 4;

/// Files that no check looks at.
const DOCUMENTS: &[&str] = &[
    "adoc", "gif", "ico", "jpeg", "jpg", "md", "pdf", "png", "rst", "svg", "txt", "webp",
];

/// What to check after a change.
///
/// There is no way to leave it out: when there was, models did so every time and learned of their errors later.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuickCheck {
    /// Whether the changed projects still compile.
    #[default]
    Compile,
    /// That, and the test files that were changed.
    Test,
}

/// Checks the projects of changed files.
pub struct AfterChanges {
    files: Arc<dyn Files>,
    /// `None` when the run has no commands.
    checks: Option<RunChecks>,
    /// Commands that took too long once. They are not tried again in this run.
    slow: Mutex<HashSet<Vec<String>>>,
}

impl AfterChanges {
    /// Checks with these commands, or explains that there are none.
    pub fn new(files: Arc<dyn Files>, checks: Option<RunChecks>) -> Self {
        Self {
            files,
            checks,
            slow: Mutex::default(),
        }
    }

    /// Checks what these files belong to. The changes are made already, so whatever happens here is only told.
    pub async fn check(
        &self,
        changed: &[WorkspacePath],
        quick: QuickCheck,
        scope: &RunScope,
    ) -> (String, Vec<Fact>) {
        let changed: Vec<_> = changed
            .iter()
            .filter(|path| is_code(path))
            .cloned()
            .collect();
        if changed.is_empty() {
            return (String::new(), Vec::new());
        }
        let checks = self.checks.as_ref();
        let may_run = !scope.without.contains(&Access::RunCommands);
        let Some(checks) = checks.filter(|_| may_run) else {
            let text = "No check ran, because commands cannot run here.";
            return (text.into(), Vec::new());
        };
        let projects = match find_projects(self.files.as_ref(), &changed, scope).await {
            Ok(projects) => projects,
            Err(problem) => return (format!("No check ran. {problem}"), Vec::new()),
        };
        let tests = self.test_files(&changed, quick).await;
        let (wanted, mut texts) = self.wanted(&projects, &changed, &tests);
        let mut facts = Vec::new();
        for chosen in wanted {
            let wanted = WantedCheck {
                chosen,
                changed: changed.clone(),
                limits: LIMITS,
            };
            let report = checks.run(&wanted, scope).await;
            facts.extend(report.facts.clone());
            if report.is_stopped() {
                break;
            }
            self.remember_slow(&wanted.chosen, &report);
            texts.push(report.text);
        }
        (texts.join("\n"), facts)
    }

    /// The changed files that look like tests and still exist, when tests are wanted.
    async fn test_files(&self, changed: &[WorkspacePath], quick: QuickCheck) -> Vec<WorkspacePath> {
        let mut tests = Vec::new();
        for path in changed {
            let name = path.as_str().to_lowercase();
            let is_test = name.contains("test") || name.contains("spec");
            if quick == QuickCheck::Test && is_test && exists(self.files.as_ref(), path).await {
                tests.push(path.clone());
            }
        }
        tests
    }

    /// The checks to run, and what to tell about files that have none.
    fn wanted(
        &self,
        projects: &[Project],
        changed: &[WorkspacePath],
        tests: &[WorkspacePath],
    ) -> (Vec<Chosen>, Vec<String>) {
        let mut wanted: Vec<Chosen> = Vec::new();
        let mut unchecked = Vec::new();
        for file in changed {
            let mut checks = checks_of_file(projects, QUICK, file);
            if checks.is_empty() {
                unchecked.push(file.as_str());
            }
            let tests = if tests.contains(file) {
                tests_in(projects, file)
            } else {
                Vec::new()
            };
            checks.extend(tests.iter().map(|(project, check)| (*project, check)));
            for (project, check) in checks {
                let is_there = wanted.iter().any(|chosen| chosen.checks[0] == *check);
                if !is_there {
                    wanted.push(chosen(projects, project, check));
                }
            }
        }
        let mut texts = Vec::new();
        if !unchecked.is_empty() {
            texts.push(format!(
                "No quick check is known for {}.",
                unchecked.join(", ")
            ));
        }
        let slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
        let (skipped, mut wanted): (Vec<_>, Vec<_>) = wanted
            .into_iter()
            .partition(|chosen| slow.contains(&chosen.checks[0].words));
        let later = wanted.split_off(wanted.len().min(MOST));
        for chosen in skipped.iter().chain(&later) {
            texts.push(format!(
                "Not run now, use run_check when you are done: {} in {}.",
                chosen.checks[0].line(),
                chosen.checks[0].folder.as_str()
            ));
        }
        (wanted, texts)
    }

    fn remember_slow(&self, chosen: &Chosen, report: &Report) {
        if report.did_not_run() == Some(ToolProblem::TimedOut) {
            let mut slow = self.slow.lock().unwrap_or_else(PoisonError::into_inner);
            slow.extend(chosen.checks.iter().map(|check| check.words.clone()));
        }
    }
}

/// One command as a check of its own, so that it is not repeated and its result is told alone. It covers the project
/// when there is no other command for the same.
fn chosen(projects: &[Project], project: &WorkspacePath, check: &Check) -> Chosen {
    let same_kind = projects
        .iter()
        .filter(|other| other.folder == *project && other.part_of.is_none())
        .flat_map(|project| &project.checks)
        .filter(|other| other.kind == check.kind);
    let others: Vec<_> = same_kind.filter(|other| *other != check).collect();
    Chosen {
        project: project.clone(),
        kind: check.kind,
        checks: vec![check.clone()],
        covers: if others.is_empty() {
            CheckCovers::Everything
        } else {
            CheckCovers::Part
        },
    }
}

/// The checks that run the tests of this file.
fn tests_in<'a>(projects: &'a [Project], file: &WorkspacePath) -> Vec<(&'a WorkspacePath, Check)> {
    let wanted = WantedTest {
        file: Some(file.clone()),
        name: None,
    };
    checks_of_file(projects, &[CheckKind::Test], file)
        .into_iter()
        .filter_map(|(project, check)| {
            let mut only = only_test(std::slice::from_ref(check), &wanted).ok()?;
            Some((project, only.pop()?))
        })
        .collect()
}

fn is_code(path: &WorkspacePath) -> bool {
    let name = path.file_name();
    let ending = name
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_lowercase());
    let is_document = ending.is_some_and(|ending| DOCUMENTS.contains(&ending.as_str()));
    let is_ours = path.as_str().starts_with(".rusty/");
    !is_document && !is_ours && name != "LICENSE"
}
