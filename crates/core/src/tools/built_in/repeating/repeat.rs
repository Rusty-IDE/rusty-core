//! The tool that runs something many times.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::runs::{compared, Runs};
use crate::{
    protocol::{
        Access, CommandLimits, Job, JobKind, JobWork, Jobs, RunScope, Timeout, ToolName,
        ToolOutcome,
    },
    tools::{
        built_in::running::{start_job, AnsweredCommand, KeptOutputs, Program},
        Commands, ToolAbout, TypedTool,
    },
};

/// How often, when the model does not say.
const USUAL_TIMES: u32 = 10;

/// The most runs of one call.
const MOST_TIMES: u32 = 1_000;

/// How long one run may take when the model does not say.
const USUAL: Duration = Duration::from_secs(5 * 60);

/// After this, no further run begins: while the model waits, and in the background.
const ALL_RUNS: [Duration; 2] = [
    Duration::from_secs(30 * 60),
    Duration::from_secs(4 * 60 * 60),
];

/// Runs programs again and again.
pub struct Repeat {
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    jobs: Arc<dyn Jobs>,
}

/// What to run, and how often.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepeatArguments {
    /// What to run. An exit code other than 0 counts as a failure, and so does a run that hangs.
    run: Program,
    /// How often: 10 when left out and at most 1000.
    times: Option<u32>,
    /// Go on after a failure, to learn how often it fails. Otherwise the first failure ends it.
    #[serde(default)]
    keep_going: bool,
    /// Another way to do the same. The two take turns, and you learn which one is faster.
    against: Option<Program>,
    /// When to stop one run, as hung: 300 when left out.
    time_limit_seconds: Option<u64>,
    /// Go on at once and get the result later.
    #[serde(default)]
    background: bool,
}

impl Repeat {
    /// Runs these commands, keeps long output, and starts background work as jobs.
    pub fn new(
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            commands,
            outputs,
            jobs,
        }
    }
}

#[async_trait]
impl TypedTool for Repeat {
    type Arguments = RepeatArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("repeat".into()),
            description: "Runs the same command many times and says how often it failed, with each different failure once, and \
                          how long it took. Use it for what fails only sometimes, to see that a correction of that holds, \
                          and with against to compare the speed of two ways. Run one test or one small program, not a whole \
                          build."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: RepeatArguments, scope: &RunScope) -> ToolOutcome {
        let background = arguments.background;
        let total = arguments.time_limit_seconds;
        let limits = CommandLimits {
            total: total.map_or(USUAL, Duration::from_secs),
            quiet: None,
        };
        let programs = [Some(arguments.run), arguments.against];
        let commands = programs
            .into_iter()
            .flatten()
            .map(|program| AnsweredCommand {
                command: program.command(Some(limits)),
                commands: self.commands.clone(),
                outputs: self.outputs.clone(),
            });
        let work = Repeated {
            runs: commands.map(Runs::new).collect(),
            times: arguments.times.unwrap_or(USUAL_TIMES).clamp(1, MOST_TIMES),
            keep_going: arguments.keep_going,
            longest: ALL_RUNS[usize::from(background)],
        };
        if !background {
            return work.answer(scope).await;
        }
        let job = Job {
            label: format!("{} times: {}", work.times, work.runs[0].name()),
            kind: JobKind::Ends,
            work: Box::new(work),
            input: None,
        };
        start_job(self.jobs.as_ref(), job, scope)
    }
}

/// The work, now or in the background.
struct Repeated {
    /// One command, or the two that are compared.
    runs: Vec<Runs>,
    times: u32,
    keep_going: bool,
    longest: Duration,
}

impl Repeated {
    async fn answer(mut self, scope: &RunScope) -> ToolOutcome {
        let latest = Instant::now() + self.longest;
        let compares = self.runs.len() > 1;
        // The first run finds empty caches, so it would make the first command look slow.
        let first = u32::from(!compares);
        let mut rounds = 0;
        for round in first..=self.times {
            for runs in &mut self.runs {
                if let Err(ended) = runs.run_once(round, scope).await {
                    return ended;
                }
            }
            rounds = round;
            let failed = self.runs.iter().any(Runs::have_failed);
            if (failed && !self.keep_going) || Instant::now() > latest {
                break;
            }
        }
        let mut parts: Vec<_> = self.runs.iter().map(Runs::text).collect();
        if let [one, other] = self.runs.as_slice() {
            parts.extend(compared(one, other));
        }
        if rounds < self.times && !self.runs.iter().any(Runs::have_failed) {
            parts.push(format!(
                "The time was over, so it ended before all {} runs.",
                self.times
            ));
        }
        ToolOutcome::Done {
            text: parts.join("\n\n"),
            facts: self.runs.iter().map(Runs::fact).collect(),
        }
    }
}

#[async_trait]
impl JobWork for Repeated {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        self.answer(scope).await
    }
}
