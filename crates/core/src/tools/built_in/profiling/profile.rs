//! The tool that measures a program.

use std::{collections::HashMap, fs, io, sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use tempfile::TempDir;
use tokio::time::sleep;

use super::profilers::{profiler_for, Measure, Plan, Profiler};
use crate::{
    protocol::{
        Access, Command, CommandLimits, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem,
    },
    tools::{
        built_in::running::{AnsweredCommand, KeptOutputs, Program},
        Commands, ToolAbout, TypedTool,
    },
};

/// How long the program may take when the model does not say, and at most, in seconds.
const USUAL: u64 = 300;
const LONGEST: u64 = 1_800;

/// How long a profiler beside the program may still write after the program ended.
const WRITES: Duration = Duration::from_secs(60);

/// How long the report may take. Large recordings take a while to read.
const REPORT: Duration = Duration::from_secs(5 * 60);

/// Measures programs.
pub struct Profile {
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
}

/// What to measure.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileArguments {
    /// The program, such as `python3` with its file, or the built program of a compiled language.
    run: Program,
    /// What you want to know.
    measure: Measure,
    /// When to stop it: 300 when left out and at most 1800.
    time_limit_seconds: Option<u64>,
}

impl Profile {
    /// Measures with these commands, and keeps long reports.
    pub fn new(commands: Arc<dyn Commands>, outputs: Arc<KeptOutputs>) -> Self {
        Self { commands, outputs }
    }

    async fn answer(&self, command: Command, total: Duration, scope: &RunScope) -> ToolOutcome {
        let limits = CommandLimits { total, quiet: None };
        let command = AnsweredCommand {
            command: Command {
                limits: Some(limits),
                ..command
            },
            commands: self.commands.clone(),
            outputs: self.outputs.clone(),
        };
        command.answer(scope).await
    }

    /// Runs the program, and what watches it.
    async fn watch(&self, plan: &Plan, total: Duration, scope: &RunScope) -> ToolOutcome {
        let program = self.answer(plan.run.clone(), total, scope);
        let Some(beside) = plan.beside.clone() else {
            return program.await;
        };
        // It gets a moment to look for the program before that starts.
        let program = async {
            sleep(Duration::from_millis(500)).await;
            program.await
        };
        let mut watching = Box::pin(self.answer(beside, total + WRITES, scope));
        tokio::pin!(program);
        tokio::select! {
            outcome = &mut program => {
                tokio::time::timeout(WRITES, watching).await.ok();
                outcome
            }
            watched = &mut watching => match watched {
                ToolOutcome::Done { .. } => program.await,
                // It was refused or could not start, so there would be no report.
                ended @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => ended,
            },
        }
    }

    /// The report, or why there is none.
    async fn report(&self, plan: Plan, data: &str, scope: &RunScope) -> Result<String, String> {
        let Some(report) = plan.report else {
            let text = fs::read_to_string(data);
            return text.map_err(|error| error.to_string());
        };
        match self.answer(report, REPORT, scope).await {
            ToolOutcome::Done { text, .. } => match text.strip_prefix("exit code 0\n") {
                Some(report) => Ok(report.into()),
                None => Err(text),
            },
            ToolOutcome::Failed { text, .. } => Err(text),
            ToolOutcome::Stopped { .. } => Err("It was stopped.".into()),
        }
    }
}

#[async_trait]
impl TypedTool for Profile {
    type Arguments = ProfileArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("profile".into()),
            description: "Runs a program once and shows in which functions its time goes, or what fills its memory. It knows \
                          Python, Node, Java, Go tests, .NET, Ruby and compiled programs, and uses the profiler of each. The \
                          program has to end by itself, so for a server measure a test or a small script that calls the \
                          slow part."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: ProfileArguments, scope: &RunScope) -> ToolOutcome {
        let profiler = match profiler_for(&arguments.run, arguments.measure) {
            Ok(profiler) => profiler,
            Err(text) => return failed(ToolProblem::BadArguments, text),
        };
        let seconds = arguments.time_limit_seconds.unwrap_or(USUAL).min(LONGEST);
        let place = match Place::new(profiler, seconds) {
            Ok(place) => place,
            Err(error) => return failed(ToolProblem::Internal, error.to_string()),
        };
        let plan = profiler.plan(&arguments.run, place.words);
        let program = self.watch(&plan, Duration::from_secs(seconds), scope).await;
        let (ToolOutcome::Done { text, facts } | ToolOutcome::Failed { text, facts, .. }) = program
        else {
            return program;
        };
        let (name, needs) = (&profiler.name, &profiler.needs);
        match self.report(plan, &place.data, scope).await {
            _ if scope.cancel.is_cancelled() => ToolOutcome::Stopped { facts },
            Ok(report) => ToolOutcome::Done {
                text: format!(
                    "{report}\n\nMeasured with {name}. {needs}\nThe program itself:\n{text}"
                ),
                facts,
            },
            Err(problem) => ToolOutcome::Failed {
                problem: ToolProblem::WorkFailed,
                text: format!(
                    "{name} gave no report. {needs}\n{problem}\n\nThe program itself:\n{text}"
                ),
                facts,
            },
        }
    }
}

/// Where a profiler writes. Removed when the measurement is over.
struct Place {
    _folder: TempDir,
    data: String,
    words: HashMap<&'static str, String>,
}

impl Place {
    fn new(profiler: &Profiler, seconds: u64) -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let script = folder.path().join("script");
        fs::write(&script, &profiler.script)?;
        let data = folder.path().join("data").to_string_lossy().into_owned();
        let words = HashMap::from([
            ("{data}", data.clone()),
            ("{script}", script.to_string_lossy().into_owned()),
            ("{seconds}", seconds.to_string()),
        ]);
        Ok(Self {
            _folder: folder,
            data,
            words,
        })
    }
}

fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
