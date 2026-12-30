//! The tools with an analysis that says what it was asked.

use std::{future::pending, sync::Arc};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{
    repo_tools::{Asking, BlastRadius, InfraMap, RepoContext, RepoHealth, LONGEST_ANSWER},
    AnalysisProblem, ProjectAnalysis,
};
use crate::{
    protocol::{Access, CallId, RunScope, Tool, ToolCall, ToolOutcome, ToolProblem, WorkspacePath},
    test_support::run_scope,
    tools::{ChangedFile, Typed},
};

/// What the analysis does.
enum Repeating {
    /// Says which question it was and about what.
    Question,
    /// Answers with this.
    Text(String),
    Fails,
    /// Never answers.
    Works,
}

impl Repeating {
    async fn answer(
        &self,
        question: &str,
        paths: &[WorkspacePath],
    ) -> Result<String, AnalysisProblem> {
        match self {
            Self::Question => {
                let paths: Vec<_> = paths.iter().map(WorkspacePath::as_str).collect();
                Ok(format!("{question}: {}", paths.join(", ")))
            }
            Self::Text(text) => Ok(text.clone()),
            Self::Fails => Err(AnalysisProblem("no disk".into())),
            Self::Works => pending().await,
        }
    }
}

#[async_trait]
impl ProjectAnalysis for Repeating {
    async fn context(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        self.answer("context", paths).await
    }

    async fn blast_radius(
        &self,
        paths: &[WorkspacePath],
        names: &[String],
    ) -> Result<String, AnalysisProblem> {
        self.answer(&format!("radius of {names:?}"), paths).await
    }

    async fn infrastructure(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        self.answer("infrastructure", paths).await
    }

    async fn health(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        self.answer("health", paths).await
    }

    async fn reached(
        &self,
        paths: &[WorkspacePath],
        score: f64,
    ) -> Result<String, AnalysisProblem> {
        self.answer(&format!("reached {score}"), paths).await
    }

    async fn made_worse(&self, _: &[ChangedFile]) -> Result<Option<String>, AnalysisProblem> {
        Ok(None)
    }
}

fn tools(analysis: Repeating) -> [Box<dyn Tool>; 4] {
    tools_of(Asking {
        analysis: Arc::new(analysis),
        changes_are_drafts: false,
    })
}

fn tools_of(asking: Asking) -> [Box<dyn Tool>; 4] {
    [
        Box::new(Typed::new(RepoContext(asking.clone()))),
        Box::new(Typed::new(BlastRadius(asking.clone()))),
        Box::new(Typed::new(RepoHealth(asking.clone()))),
        Box::new(Typed::new(InfraMap(asking))),
    ]
}

async fn call(tool: &dyn Tool, arguments: Value, scope: &RunScope) -> ToolOutcome {
    let call = ToolCall {
        call: CallId("1".into()),
        tool: tool.spec().name.clone(),
        arguments,
    };
    tool.run(call, scope).await
}

fn done(outcome: ToolOutcome) -> String {
    match outcome {
        ToolOutcome::Done { text, .. } => text,
        other @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn each_tool_asks_its_own_question() {
    let paths = json!({ "paths": ["src/a.rs", "./docs/"] });
    let mut said = Vec::new();
    for tool in tools(Repeating::Question) {
        let text = done(call(tool.as_ref(), paths.clone(), &run_scope()).await);
        said.push(format!("{} {text}", tool.spec().name.0));
        // So that every mode and every helper gets it, and nobody is asked.
        assert_eq!(tool.spec().access, [Access::ReadFiles]);
    }
    let expected = [
        "repo_context context: src/a.rs, docs",
        "blast_radius radius of []: src/a.rs, docs",
        "repo_health health: src/a.rs, docs",
        "infra_map infrastructure: src/a.rs, docs",
    ];
    assert_eq!(said, expected);
}

#[tokio::test]
async fn without_paths_it_is_about_the_whole_project_but_a_change_must_be_named() {
    let [context, radius, health, _] = tools(Repeating::Question);
    let scope = run_scope();
    assert_eq!(
        done(call(context.as_ref(), json!({}), &scope).await),
        "context: "
    );
    assert_eq!(
        done(call(health.as_ref(), json!({}), &scope).await),
        "health: "
    );
    for arguments in [json!({}), json!({ "paths": [] })] {
        let outcome = call(radius.as_ref(), arguments, &scope).await;
        let ToolOutcome::Failed { problem, text, .. } = outcome else {
            panic!("it must be refused: {outcome:?}");
        };
        assert_eq!(problem, ToolProblem::BadArguments);
        assert!(text.contains("paths"), "{text}");
    }
}

#[tokio::test]
async fn a_change_can_name_what_is_different_in_the_files() {
    let [_, radius, _, _] = tools(Repeating::Question);
    let asked = json!({ "paths": ["a.rs"], "names": ["price"] });
    let text = done(call(radius.as_ref(), asked, &run_scope()).await);
    assert_eq!(text, "radius of [\"price\"]: a.rs");
}

#[tokio::test]
async fn health_measures_against_a_score_when_there_is_one() {
    let [_, _, health, _] = tools(Repeating::Question);
    let scope = run_scope();
    let asked = json!({ "paths": ["src"], "at_least": 7 });
    let text = done(call(health.as_ref(), asked, &scope).await);
    assert_eq!(text, "reached 7: src");
    for score in [0.5, 10.5, 70.0] {
        let outcome = call(health.as_ref(), json!({ "at_least": score }), &scope).await;
        let ToolOutcome::Failed { problem, text, .. } = outcome else {
            panic!("no file can have this score: {outcome:?}");
        };
        assert_eq!(problem, ToolProblem::BadArguments);
        assert!(text.contains("from 1 to 10"), "{text}");
    }
}

#[tokio::test]
async fn a_long_answer_is_cut_after_a_whole_line() {
    let line = "ä line of the answer\n";
    let long = line.repeat(1_000);
    let [context, ..] = tools(Repeating::Text(long));
    let text = done(call(context.as_ref(), json!({}), &run_scope()).await);
    let (kept, note) = text.split_once("\n[Cut,").expect("it says so");
    assert!(kept.lines().all(|kept| kept == line.trim_end()));
    assert!(kept.len() <= LONGEST_ANSWER && kept.len() > LONGEST_ANSWER - line.len());
    assert!(note.contains("fewer files"), "{note}");
}

#[tokio::test]
async fn in_virtual_mode_the_answer_says_that_it_does_not_know_the_drafts() {
    for (drafts, says_so) in [(true, true), (false, false)] {
        let asking = Asking {
            analysis: Arc::new(Repeating::Question),
            changes_are_drafts: drafts,
        };
        for tool in tools_of(asking) {
            let paths = json!({ "paths": ["a.rs"] });
            let text = done(call(tool.as_ref(), paths, &run_scope()).await);
            assert_eq!(text.contains("drafts"), says_so, "{text}");
            assert!(text.ends_with(": a.rs"), "{text}");
        }
    }
}

#[tokio::test]
async fn a_problem_is_told_together_with_another_way() {
    let [context, ..] = tools(Repeating::Fails);
    let outcome = call(context.as_ref(), json!({}), &run_scope()).await;
    let ToolOutcome::Failed { problem, text, .. } = outcome else {
        panic!("it cannot work: {outcome:?}");
    };
    assert_eq!(problem, ToolProblem::WorkFailed);
    assert!(
        text.contains("analysed: no disk. Use search_codebase"),
        "{text}"
    );
}

#[tokio::test]
async fn a_cancelled_run_does_not_wait_for_the_answer() {
    let [context, ..] = tools(Repeating::Works);
    let scope = run_scope();
    scope.cancel.cancel();
    let outcome = call(context.as_ref(), json!({}), &scope).await;
    assert!(
        matches!(outcome, ToolOutcome::Stopped { .. }),
        "{outcome:?}"
    );
}
