//! The tool that checks a project.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    projects::{checks_for, find_projects, only_test, CheckKind, Chosen, WantedTest},
    report::shown_folder,
    run_checks::{RunChecks, WantedCheck, USUAL},
};
use crate::{
    protocol::{
        Access, CheckCovers, Job, JobKind, JobWork, Jobs, RunScope, Timeout, ToolName, ToolOutcome,
        ToolProblem, WorkspacePath,
    },
    tools::{built_in::running::start_job, Files, ToolAbout, TypedTool},
};

/// Checks a project with the commands it is known to use.
pub struct RunCheck {
    files: Arc<dyn Files>,
    checks: RunChecks,
    jobs: Arc<dyn Jobs>,
}

/// What to check.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckArguments {
    /// What to find out or to put in order.
    check: CheckKind,
    /// The folder of the project, or of one part of it such as a crate. Only needed when there are several projects.
    #[serde(default)]
    path: WorkspacePath,
    /// Run only the tests in this file. Only for the check test.
    test_file: Option<WorkspacePath>,
    /// Run only the tests with this name. Only for the check test.
    test_name: Option<String>,
    /// Go on at once and get the result later, for something slow.
    #[serde(default)]
    background: bool,
}

impl RunCheck {
    /// Runs these checks.
    pub fn new(files: Arc<dyn Files>, checks: RunChecks, jobs: Arc<dyn Jobs>) -> Self {
        Self {
            files,
            checks,
            jobs,
        }
    }

    /// The checks that are meant. Fails with a text for the model.
    async fn choose(&self, arguments: CheckArguments, scope: &RunScope) -> Result<Chosen, String> {
        let wanted = WantedTest {
            file: arguments.test_file,
            name: arguments.test_name,
        };
        let one_test = wanted != WantedTest::default();
        if one_test && arguments.check != CheckKind::Test {
            return Err("test_file and test_name only work with the check test.".into());
        }
        // A test file says which project is meant when no path does.
        let path = match &wanted.file {
            Some(file) if arguments.path == WorkspacePath::default() => file,
            Some(_) | None => &arguments.path,
        };
        let projects =
            find_projects(self.files.as_ref(), std::slice::from_ref(path), scope).await?;
        let mut chosen = checks_for(&projects, arguments.check, path)?;
        if one_test {
            chosen.checks = only_test(&chosen.checks, &wanted)?;
            chosen.covers = CheckCovers::Part;
        }
        Ok(chosen)
    }
}

#[async_trait]
impl TypedTool for RunCheck {
    type Arguments = CheckArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("run_check".into()),
            description: "Checks a project with its own commands: whether it compiles, follows its lint rules, passes its \
                          tests, builds or is formatted. fix_lint and fix_format correct its files, and install gets \
                          what it depends on. The answer begins with PASSED, DONE, FAILED or DID NOT RUN; the last \
                          says nothing about the code. Prefer it to run_command for all of these. While you work, run the \
                          tests of what you changed, and all tests once at the end. Works for any language: when a \
                          project is not known yet, the answer says how to teach it."
                .into(),
            access: vec![Access::ReadFiles, Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: CheckArguments, scope: &RunScope) -> ToolOutcome {
        let background = arguments.background;
        let chosen = self.choose(arguments, scope).await;
        if scope.cancel.is_cancelled() {
            return ToolOutcome::Stopped { facts: Vec::new() };
        }
        let chosen = match chosen {
            Ok(chosen) => chosen,
            Err(problem) => {
                return ToolOutcome::Failed {
                    problem: ToolProblem::BadArguments,
                    text: format!("DID NOT RUN: {problem}"),
                    facts: Vec::new(),
                }
            }
        };
        let label = format!(
            "{} in {}",
            chosen.kind.name(),
            shown_folder(&chosen.project)
        );
        let work = CheckWork {
            checks: self.checks.clone(),
            wanted: WantedCheck {
                chosen,
                changed: Vec::new(),
                limits: USUAL,
            },
        };
        if !background {
            return work.answer(scope).await;
        }
        let job = Job {
            label,
            kind: JobKind::Ends,
            work: Box::new(work),
            input: None,
        };
        start_job(self.jobs.as_ref(), job, scope)
    }
}

/// A check, now or in the background.
struct CheckWork {
    checks: RunChecks,
    wanted: WantedCheck,
}

impl CheckWork {
    async fn answer(&self, scope: &RunScope) -> ToolOutcome {
        self.checks.run(&self.wanted, scope).await.outcome()
    }
}

#[async_trait]
impl JobWork for CheckWork {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        self.answer(scope).await
    }
}
