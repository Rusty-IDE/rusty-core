//! The tools, one for each question.

use std::{future::Future, ops::RangeInclusive, sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{AnalysisProblem, ProjectAnalysis};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{ToolAbout, TypedTool},
};

/// How long an answer may be, in bytes. It is sent again with every later message.
pub(super) const LONGEST_ANSWER: usize = 8_000;

/// Long enough to analyse a large project for the first time.
const TIME: Duration = Duration::from_secs(300);

const SCORES: RangeInclusive<f64> = 1.0..=10.0;

const DRAFTS: &str =
    "[This is about the files as they are on disk. The drafts of this chat are not in it.]\n";

/// What all need.
#[derive(Clone)]
pub(super) struct Asking {
    pub analysis: Arc<dyn ProjectAnalysis>,
    pub changes_are_drafts: bool,
}

/// What is this, and is it risky to touch?
pub(super) struct RepoContext(pub Asking);

/// What can break?
pub(super) struct BlastRadius(pub Asking);

/// Is it better or worse now?
pub(super) struct RepoHealth(pub Asking);

/// How does the infrastructure hang together?
pub(super) struct InfraMap(pub Asking);

/// What to look at.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ContextArguments {
    /// Files or folders. Leave it out to get to know the whole project.
    #[serde(default)]
    paths: Vec<WorkspacePath>,
}

/// What will change.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RadiusArguments {
    /// Every file or folder that you will change, move or delete, or have changed.
    paths: Vec<WorkspacePath>,
    /// Names in these files that will behave differently, be renamed or go away, such as `parse_order`. Every line that
    /// uses them is listed.
    #[serde(default)]
    names: Vec<String>,
}

/// Where to look.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MapArguments {
    /// Folders of modules or units. Leave it out for all of them.
    #[serde(default)]
    paths: Vec<WorkspacePath>,
}

/// What to measure.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct HealthArguments {
    /// Files or folders. Leave it out for the whole project.
    #[serde(default)]
    paths: Vec<WorkspacePath>,
    /// The score a goal asks for, from 1 to 10.
    #[serde(default)]
    at_least: Option<f64>,
}

#[async_trait]
impl TypedTool for RepoContext {
    type Arguments = ContextArguments;

    fn about(&self) -> ToolAbout {
        let description = "Tells what files, folders or the whole project are, without reading them: what they define, what \
                           they use, who uses them, which routes and tests belong to them, how often they change and break, \
                           and how good the code is. Use it to get to know a project or a folder, and for a file before you \
                           change it. It knows how code is connected; for words in the text, use search_codebase.";
        about("repo_context", description)
    }

    async fn run(&self, arguments: ContextArguments, scope: &RunScope) -> ToolOutcome {
        let answer = self.0.analysis.context(&arguments.paths);
        self.0.outcome(answer, scope).await
    }
}

#[async_trait]
impl TypedTool for BlastRadius {
    type Arguments = RadiusArguments;

    fn about(&self) -> ToolAbout {
        let description = "Tells how far a change reaches, before you make it: the files that depend on these, directly and \
                           through others, the routes and commands it reaches, files that usually change together with \
                           them, and the tests to run. With names, also every line that uses these functions, types or \
                           fields. Use it before you change code that something else may use, and again after a large \
                           change to see what you forgot. Name everything that changes in one call.";
        ToolAbout {
            old_names: vec![ToolName("repo_impact".into())],
            ..about("blast_radius", description)
        }
    }

    async fn run(&self, arguments: RadiusArguments, scope: &RunScope) -> ToolOutcome {
        if arguments.paths.is_empty() {
            let text = "Name at least one file or folder in paths.";
            return failed(ToolProblem::BadArguments, text.into());
        }
        let answer = self
            .0
            .analysis
            .blast_radius(&arguments.paths, &arguments.names);
        self.0.outcome(answer, scope).await
    }
}

#[async_trait]
impl TypedTool for RepoHealth {
    type Arguments = HealthArguments;

    fn about(&self) -> ToolAbout {
        let description = "Measures how easy code is to understand and change, from 1 (bad) to 10 (good). For files: the score \
                           now and at the last commit, what lowers it, and how to improve that. Use it after you changed \
                           code, to see that it did not get worse. Without paths: what to improve first in the project. \
                           With at_least: how many files in these folders or in the project are below that score, which \
                           ones, and the average. Use that when all of the code has to reach a score.";
        about("repo_health", description)
    }

    async fn run(&self, arguments: HealthArguments, scope: &RunScope) -> ToolOutcome {
        let HealthArguments { paths, at_least } = arguments;
        let analysis = &self.0.analysis;
        match at_least {
            None => self.0.outcome(analysis.health(&paths), scope).await,
            Some(score) if SCORES.contains(&score) => {
                self.0.outcome(analysis.reached(&paths, score), scope).await
            }
            Some(_) => {
                let text = "at_least must be a score from 1 to 10.";
                failed(ToolProblem::BadArguments, text.into())
            }
        }
    }
}

#[async_trait]
impl TypedTool for InfraMap {
    type Arguments = MapArguments;

    fn about(&self) -> ToolAbout {
        let description = "Shows how the infrastructure in the project hangs together, without reading every file: what is \
                           applied by itself and where its state is, which modules are shared and who uses them, in which \
                           order units of Terragrunt depend on each other, the other files such as pipelines and charts, and \
                           open security issues. With paths of modules or units: their resources, inputs and outputs with \
                           lines. It reads the code, and not what runs in the cloud.";
        about("infra_map", description)
    }

    async fn run(&self, arguments: MapArguments, scope: &RunScope) -> ToolOutcome {
        let answer = self.0.analysis.infrastructure(&arguments.paths);
        self.0.outcome(answer, scope).await
    }
}

fn about(name: &str, description: &str) -> ToolAbout {
    ToolAbout {
        name: ToolName(name.into()),
        description: description.into(),
        access: vec![Access::ReadFiles],
        extra_access: Vec::new(),
        timeout: Timeout::After(TIME),
        old_names: Vec::new(),
    }
}

impl Asking {
    /// Waits for the answer, and makes it fit for the model.
    async fn outcome(
        &self,
        answer: impl Future<Output = Result<String, AnalysisProblem>> + Send,
        scope: &RunScope,
    ) -> ToolOutcome {
        let answer = tokio::select! {
            answer = answer => answer,
            () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
        };
        match answer {
            Ok(text) => ToolOutcome::Done {
                text: self.shown(text),
                facts: Vec::new(),
            },
            Err(AnalysisProblem(why)) => failed(
                ToolProblem::WorkFailed,
                format!(
                    "The project could not be analysed: {why}. Use search_codebase and read_file instead."
                ),
            ),
        }
    }

    fn shown(&self, mut text: String) -> String {
        if text.len() > LONGEST_ANSWER {
            let line_ends = text.match_indices('\n').map(|(end, _)| end);
            let fitting = line_ends.take_while(|end| *end <= LONGEST_ANSWER);
            text.truncate(fitting.last().unwrap_or(0));
            text.push_str("\n[Cut, because it is too long. Ask about fewer files or folders to see the rest.]");
        }
        if self.changes_are_drafts {
            text.insert_str(0, DRAFTS);
        }
        text
    }
}

fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
