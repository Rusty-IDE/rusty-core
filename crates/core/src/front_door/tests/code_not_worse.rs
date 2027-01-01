//! Whole runs that make the code worse, as far as an analysis says that does not like the word "two".

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::json;

use super::support::{bench_built, change, request, Bench, Turn, User};
use crate::{
    analysis::{AnalysisProblem, ProjectAnalysis, CODE_NOT_WORSE},
    protocol::{CheckName, CheckResult, GoalChoice, Mode, RunEvent, RunOutcome, WorkspacePath},
    recipe::RecipeBuilder,
    test_support::put,
    tools::ChangedFile,
};

/// Writes down what it is asked about.
#[derive(Default)]
struct NoTwo {
    seen: Mutex<Vec<String>>,
    is_broken: bool,
}

#[async_trait]
impl ProjectAnalysis for NoTwo {
    async fn context(&self, _: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        Ok(String::new())
    }

    async fn blast_radius(
        &self,
        _: &[WorkspacePath],
        _: &[String],
    ) -> Result<String, AnalysisProblem> {
        Ok(String::new())
    }

    async fn infrastructure(&self, _: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        Ok(String::new())
    }

    async fn health(&self, _: &[WorkspacePath]) -> Result<String, AnalysisProblem> {
        Ok(String::new())
    }

    async fn reached(&self, _: &[WorkspacePath], _: f64) -> Result<String, AnalysisProblem> {
        Ok(String::new())
    }

    async fn made_worse(&self, changed: &[ChangedFile]) -> Result<Option<String>, AnalysisProblem> {
        let text = |text: &Option<Vec<u8>>| match text {
            Some(text) => String::from_utf8_lossy(text).trim().to_owned(),
            None => "nothing".into(),
        };
        let seen = changed.iter().map(|file| {
            let (before, after) = (text(&file.before), text(&file.after));
            format!("{}: {before} -> {after}", file.path.as_str())
        });
        let seen = seen.collect::<Vec<_>>().join(", ");
        let is_worse = seen.contains("-> two");
        self.seen.lock().expect("no crash holds it").push(seen);
        if self.is_broken {
            return Err(AnalysisProblem("no disk".into()));
        }
        Ok(is_worse.then(|| "a.txt says two".into()))
    }
}

fn strict(turns: Vec<Turn>) -> (Bench, Arc<NoTwo>) {
    with(NoTwo::default(), turns)
}

fn with(analysis: NoTwo, turns: Vec<Turn>) -> (Bench, Arc<NoTwo>) {
    let analysis = Arc::new(analysis);
    let given = analysis.clone();
    let bench = bench_built(User::default(), turns, |core| core.analysis(given));
    (bench, analysis)
}

fn checked(text: &str) -> RecipeBuilder {
    request(text).finish_checks(vec![CheckName(CODE_NOT_WORSE.into())])
}

fn ended(events: &[RunEvent]) -> Vec<&str> {
    let Some(RunEvent::Finished(RunOutcome::Completed { not_passed })) = events.last() else {
        panic!("it did not complete: {events:?}");
    };
    not_passed.iter().map(|name| name.0.as_str()).collect()
}

fn seen(analysis: &NoTwo) -> Vec<String> {
    analysis.seen.lock().expect("no crash holds it").clone()
}

/// What the model read before each of its turns.
fn read(bench: &Bench) -> Vec<String> {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    inputs
        .iter()
        .map(|input| format!("{:?}", input.history))
        .collect()
}

fn replace(old: &str, new: &str) -> Turn {
    let change = json!({ "kind": "replace", "path": "a.txt", "old_text": old, "new_text": new });
    Turn::Call("apply_changes", json!({ "changes": [change] }))
}

#[tokio::test]
async fn the_agent_is_told_once_and_can_correct_it() {
    let turns = vec![
        change(),
        Turn::Say("done"),
        replace("two", "three"),
        Turn::Say("better"),
    ];
    let (bench, analysis) = strict(turns);
    let events = bench.run(checked("change it")).await;
    assert!(ended(&events).is_empty());
    assert_eq!(
        seen(&analysis),
        ["a.txt: one -> two", "a.txt: one -> three"]
    );
    let read = read(&bench);
    assert!(!read[1].contains("a.txt says two"));
    assert!(
        read[2].contains("a.txt says two") && read[2].contains("only once"),
        "{}",
        read[2]
    );
}

#[tokio::test]
async fn it_may_stay_like_this_but_the_end_of_the_run_says_so() {
    let turns = vec![change(), Turn::Say("done"), Turn::Say("it has to be two")];
    let (bench, _) = strict(turns);
    let events = bench.run(checked("change it")).await;
    assert_eq!(ended(&events), [CODE_NOT_WORSE]);
}

#[tokio::test]
async fn after_a_review_of_the_goal_it_is_told_again() {
    let turns = vec![
        change(),
        Turn::Say("done"),
        Turn::Say("it stays"),
        Turn::Say("More.\nVERDICT: nearer"),
        Turn::Say("done now"),
        Turn::Say("it stays too"),
        Turn::Say("Good.\nVERDICT: done"),
    ];
    let (bench, analysis) = strict(turns);
    let events = bench.run(checked("change it").goal(GoalChoice::Set)).await;
    assert_eq!(ended(&events), [CODE_NOT_WORSE]);
    assert_eq!(seen(&analysis).len(), 4);
}

#[tokio::test]
async fn nothing_is_measured_when_nothing_changed() {
    let look = Turn::Call("read_file", json!({ "path": "a.txt" }));
    let (bench, analysis) = strict(vec![look, Turn::Say("it says one")]);
    let events = bench.run(checked("what does it say?")).await;
    let is_check = |event: &RunEvent| matches!(event, RunEvent::FinishChecked(_));
    assert!(ended(&events).is_empty() && !events.iter().any(is_check));
    assert!(seen(&analysis).is_empty());
}

#[tokio::test]
async fn drafts_are_measured_too() {
    let (bench, analysis) = strict(vec![change(), Turn::Say("done"), Turn::Say("yes")]);
    let events = bench.run(checked("change it").mode(Mode::Virtual)).await;
    assert_eq!(ended(&events), [CODE_NOT_WORSE]);
    assert_eq!(seen(&analysis)[0], "a.txt: one -> two");
}

#[cfg(unix)]
#[tokio::test]
async fn it_is_about_every_file_the_work_changed_and_no_other() {
    use super::support::run_program;
    let write = "echo five > new.txt; rm old.txt";
    let turns = vec![
        change(),
        run_program("sh", &["-c", write]),
        Turn::Say("done"),
        Turn::Say("yes"),
    ];
    let (bench, analysis) = strict(turns);
    // The user is in the middle of something.
    put(bench.folder.path(), "mine.txt", "two\n");
    put(bench.folder.path(), "old.txt", "two\n");
    bench.run(checked("change it")).await;
    assert_eq!(
        seen(&analysis)[0],
        "a.txt: one -> two, new.txt: nothing -> five"
    );
}

#[tokio::test]
async fn an_analysis_that_does_not_work_never_holds_the_agent_up() {
    let broken = NoTwo {
        is_broken: true,
        ..NoTwo::default()
    };
    let (bench, _) = with(broken, vec![change(), Turn::Say("done")]);
    let events = bench.run(checked("change it")).await;
    assert!(ended(&events).is_empty());
    let could_not = |event: &RunEvent| {
        let RunEvent::FinishChecked(reports) = event else {
            return false;
        };
        matches!(&reports[0].result, CheckResult::CouldNotRun(why) if why.0 == "no disk")
    };
    assert!(events.iter().any(could_not), "{events:?}");
}

/// The user has not decided about the first changes yet, but this run did not make them.
#[cfg(unix)]
#[tokio::test]
async fn a_later_run_is_only_about_what_it_changed_itself() {
    use super::support::run_program;
    let turns = vec![
        change(),
        Turn::Say("done"),
        Turn::Say("it stays"),
        run_program("sh", &["-c", "exit 0"]),
        Turn::Say("because"),
        replace("two", "four"),
        Turn::Say("done"),
    ];
    let (bench, analysis) = strict(turns);
    bench.run(checked("change it")).await;
    let events = bench.run(checked("why?")).await;
    assert!(ended(&events).is_empty());
    bench.run(checked("then four")).await;
    assert_eq!(seen(&analysis)[2..], ["a.txt: two -> four"]);
}
