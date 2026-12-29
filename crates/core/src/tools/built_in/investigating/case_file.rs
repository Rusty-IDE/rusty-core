//! The tool that writes the case file of an investigation.

use std::{path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use chrono::{SecondsFormat, Utc};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    case::Case,
    case_text::{for_the_model, in_a_list},
    cases::Cases,
    steps::{filled, Draft, Step},
};
use crate::{
    protocol::{Access, Fact, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{ToolAbout, TypedTool},
};

/// How many cases a list shows.
const MOST_LISTED: usize = 30;

/// Keeps the case files of a project.
pub struct CaseFile {
    project: Arc<Path>,
}

/// What to write.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaseArguments {
    /// The id of the case. Leave it out to begin a new one, or to see which cases there are.
    case: Option<String>,
    /// What to do, in order. All of it is saved, or nothing. Leave it out to only read.
    #[serde(default)]
    steps: Vec<Step>,
}

impl CaseFile {
    /// Keeps cases in the project in this folder.
    pub fn new(project: Arc<Path>) -> Self {
        Self { project }
    }
}

#[async_trait]
impl TypedTool for CaseFile {
    type Arguments = CaseArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("case_file".into()),
            description: "Keeps the case file of an investigation: the question, claims, evidence for and against them, \
                          and the answer. Send several steps in one call when you can. The answer shows the case as it is \
                          then. Without steps it shows the case, and without case and steps the list of all cases. A \
                          step on a closed case opens it again."
                .into(),
            access: vec![Access::KeepNotes],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(10)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: CaseArguments, _: &RunScope) -> ToolOutcome {
        let cases = Cases::of(&self.project);
        let work = tokio::task::spawn_blocking(move || work(&cases, arguments));
        let done = work.await.unwrap_or_else(|crash| Err(crash.to_string()));
        done.unwrap_or_else(|text| ToolOutcome::Failed {
            problem: ToolProblem::BadArguments,
            text,
            facts: Vec::new(),
        })
    }
}

fn work(cases: &Cases, arguments: CaseArguments) -> Result<ToolOutcome, String> {
    let mut steps = arguments.steps.into_iter().enumerate().peekable();
    let reads = steps.peek().is_none();
    let case = match (arguments.case, steps.peek()) {
        (None, None) => return Ok(shown(list(cases))),
        (Some(id), _) => cases.load(&id)?,
        (None, Some((_, Step::Open { title, question }))) => {
            let case = new_case(cases, title, question)?;
            steps.next();
            case
        }
        (None, Some(_)) => {
            return Err("Name the case, or begin a new one with the step \"open\".".into())
        }
    };
    if reads {
        return Ok(shown(for_the_model(&case)));
    }
    let mut draft = Draft {
        case,
        outputs: Vec::new(),
        now: now(),
    };
    for (number, step) in steps {
        let done = draft.apply(step);
        done.map_err(|problem| format!("Nothing was saved. Step {}: {problem}.", number + 1))?;
    }
    let saved = cases.save(&draft);
    saved.map_err(|problem| format!("The case was not saved: {problem}."))?;
    Ok(ToolOutcome::Done {
        text: format!("Saved.\n{}", for_the_model(&draft.case)),
        facts: vec![Fact::CaseSaved {
            status: draft.case.status,
            case: draft.case.id,
        }],
    })
}

fn new_case(cases: &Cases, title: &str, question: &str) -> Result<Case, String> {
    let (title, question) = (filled("title", title)?, filled("question", question)?);
    let id = cases.new_id(&Utc::now().format("%Y%m%d").to_string(), &title);
    Ok(Case::new(id, title, question, now()))
}

fn list(cases: &Cases) -> String {
    let all = cases.all();
    if all.is_empty() {
        return "There are no cases yet.".into();
    }
    let lines: Vec<_> = all.iter().take(MOST_LISTED).map(in_a_list).collect();
    format!(
        "{} cases, the latest first:\n{}",
        all.len(),
        lines.join("\n")
    )
}

fn shown(text: String) -> ToolOutcome {
    ToolOutcome::Done {
        text,
        facts: Vec::new(),
    }
}

/// The time as the old core wrote it.
fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}
