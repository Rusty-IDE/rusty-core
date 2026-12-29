//! Whether a run starts, and what it starts with.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::json;
use tokio::sync::Notify;
use uuid::Uuid;

use super::support::{
    bench, builder, integration, integration_named, named, request, Bench, Turn, User, CHAT,
};
use crate::{
    front_door::{CoreBuilder, StartError, Stores},
    protocol::{
        CheckName, CheckResult, Cost, CredentialError, EventStore, HistoryItem, Limits,
        ModelChoice, RunEvent, RunId, RunOutcome, RunScope, Sequence, SkillName, Tool, Usage,
    },
    run::{FinishCheck, WorkDone},
    session::{LeaseStore, LEASE_TIME},
    test_support::{fake_provider::FakeCredentials, model, Watch},
    tools::{ToolEnvironment, ToolSource, ToolSourceError, WorkspaceFolder},
};

#[tokio::test]
async fn the_pass_is_first_and_the_outcome_last() {
    let bench = bench(vec![Turn::Say("hello")]);
    let events = bench.run(request("hi")).await;
    assert!(matches!(events[0], RunEvent::LetIn(_)));
    let not_passed = Vec::new();
    let end = RunEvent::Finished(RunOutcome::Completed { not_passed });
    assert_eq!(events.last(), Some(&end));
    let asked = bench.script.inputs.lock().expect("no crash holds it");
    let tools: Vec<_> = asked[0].tools.iter().map(|tool| &tool.name.0).collect();
    assert!(tools.contains(&&"run_command".to_owned()), "{tools:?}");
}

#[tokio::test]
async fn the_next_run_knows_what_was_said() {
    let bench = bench(vec![Turn::Say("hello"), Turn::Say("again")]);
    bench.run(request("hi")).await;
    bench.run(request("and now?")).await;
    let asked = bench.script.inputs.lock().expect("no crash holds it");
    let entries = asked[1].history.iter();
    let entries = entries.filter(|item| matches!(item, HistoryItem::Entry(_)));
    assert_eq!(entries.count(), 3);
}

#[tokio::test]
async fn only_one_run_works_in_a_chat() {
    let go_on = Arc::new(Notify::new());
    let bench = bench(vec![Turn::WaitFor(go_on.clone(), "done")]);
    let (one, two) = tokio::join!(bench.start("one"), bench.start("two"));
    let (first, second) = if one.is_ok() { (one, two) } else { (two, one) };
    let first = first.expect("one of them starts");
    let Err(StartError::ConversationInUse { by }) = second else {
        panic!("the other one is refused");
    };
    assert_eq!(by, first.run());
    go_on.notify_one();
    first.outcome().await;
}

#[tokio::test]
async fn a_request_that_cannot_run_is_refused_with_every_reason_and_leaves_no_message() {
    let bench = bench(vec![]);
    let bad = request("hi")
        .skill(SkillName("review".into()))
        .parent(RunId(Uuid::from_u128(1)))
        .finish_checks(vec![CheckName("nothing".into())]);
    let mut bad = bad.build();
    bad.models = ModelChoice::One(named("nobody", "x"));
    let Err(StartError::Rejected(rejection)) = bench.core.start(bad).await else {
        panic!("it is refused");
    };
    assert_eq!(rejection.reasons.len(), 4, "{rejection:?}");
    assert_eq!(bench.saved_outcome(), "Rejected");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    assert_eq!(chat.entries, []);
    let free = bench.database.take(CHAT, RunId(Uuid::from_u128(1)));
    free.await.expect("the lease was given back");
}

#[tokio::test]
async fn a_run_that_was_let_in_but_cannot_open_ends_as_failed_without_its_message() {
    let bench = bench(vec![]);
    let mut recipe = request("hi").build();
    recipe.models = ModelChoice::One(named("test", "broken"));
    let problem = bench.core.start(recipe).await.err();
    assert!(
        matches!(problem, Some(StartError::Unavailable(_))),
        "{problem:?}"
    );
    assert_eq!(bench.saved_outcome(), "Failed");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    assert_eq!(chat.entries, []);
    let free = bench.database.take(CHAT, RunId(Uuid::from_u128(1)));
    free.await.expect("the lease was given back");
}

#[tokio::test]
async fn a_missing_sign_in_and_an_unknown_cost_are_noticed_before_the_first_call() {
    let bench = bench(vec![Turn::Say("hello")]);
    let nothing = Err(CredentialError::Missing(model().credential));
    let workspace = WorkspaceFolder::new(bench.folder.path(), None);
    let core = CoreBuilder::new(
        bench.user.clone(),
        Arc::new(FakeCredentials(Mutex::new(nothing))),
        Stores::from(bench.database.clone()),
        workspace.expect("the folder exists"),
    );
    let core = core
        .integration(integration(&bench.script))
        .integration(integration_named("own", &bench.script));
    let core = core.build().expect("the parts fit");
    let limits = Limits {
        cost: Some(Cost(1)),
        ..Limits::default()
    };
    let mut recipe = request("hi").limits(limits.clone()).build();
    let Err(StartError::Rejected(rejection)) = core.start(recipe.clone()).await else {
        panic!("it is refused");
    };
    assert_eq!(rejection.reasons[0].0, "Sign in to use large.");

    recipe.models = ModelChoice::One(named("own", "large"));
    let handle = core.start(recipe).await.expect("it needs no key");
    assert_eq!(warnings(&bench, handle.run()).await, [""; 0]);
    handle.outcome().await;

    let bench = super::support::bench(vec![Turn::Say("hello")]);
    let recipe = request("hi").limits(limits).build();
    let handle = bench.core.start(recipe).await.expect("it is let in");
    let warnings = warnings(&bench, handle.run()).await;
    assert!(warnings[0].contains("cost of large is not known"));
}

/// What the pass warns about.
async fn warnings(bench: &Bench, run: RunId) -> Vec<String> {
    let events = bench.database.read(run, Sequence(0)).await;
    let RunEvent::LetIn(pass) = &events.expect("they can be read")[0].event else {
        panic!("the pass is first");
    };
    pass.warnings.iter().map(|why| why.0.clone()).collect()
}

#[tokio::test]
async fn a_key_in_a_message_does_not_reach_the_model() {
    let bench = bench(vec![Turn::Say("hello")]);
    let key = ["sk-", "abcdefghijklmnop1234"].concat();
    bench.run(request(&format!("use {key}"))).await;
    let asked = bench.script.inputs.lock().expect("no crash holds it");
    let history = format!("{:?}", asked[0].history);
    assert!(
        history.contains("use ") && !history.contains(&key),
        "{history}"
    );
}

#[tokio::test]
async fn the_small_model_writes_the_summary() {
    let long: &'static str = Box::leak("word ".repeat(15_000).into_boxed_str());
    let turns = (0..12).map(|_| Turn::Say(long)).collect();
    let bench = bench(turns);
    for _ in 0..6 {
        bench
            .run(request("more").small_model(named("test", "small")))
            .await;
    }
    let asked = bench.script.asked.lock().expect("no crash holds it");
    assert!(asked.contains(&"small".into()), "{asked:?}");
}

#[tokio::test]
async fn what_tools_ask_the_small_model_counts() {
    let search = json!({ "request": "where one is" });
    let bench = bench(vec![
        Turn::Call("search_codebase", search),
        Turn::Say(r#"{ "queries": [{ "pattern": "one" }] }"#),
        Turn::Say("in a.txt"),
    ]);
    let small = named("test", "small");
    let events = bench.run(request("find it").small_model(small)).await;
    let usage = Usage {
        cost: Some(Cost(5)),
        ..Usage::default()
    };
    assert!(events.contains(&RunEvent::ToolsAskedModel { usage }));
    assert_eq!(bench.saved::<i64>("cost_millionths"), 5);
}

/// Never passes, so a run that has it goes on.
struct Never(CheckName);

#[async_trait]
impl FinishCheck for Never {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn applies(&self, _: &WorkDone<'_>) -> bool {
        true
    }

    async fn check(&self, _: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        CheckResult::NotFinished {
            text: "never".into(),
        }
    }
}

#[tokio::test]
async fn only_the_finish_checks_that_were_asked_for_are_done() {
    let bench = bench((0..10).map(|_| Turn::Say("done")).collect());
    let never = CheckName("never".into());
    let core = builder(&bench.folder, &bench.database, bench.user.clone())
        .integration(integration(&bench.script))
        .finish_check(Arc::new(Never(never.clone())));
    let core = core.build().expect("the parts fit");
    for wanted in [vec![], vec![never]] {
        let recipe = request("hi").finish_checks(wanted.clone()).build();
        let handle = core.start(recipe).await.expect("it is let in");
        let not_passed = wanted;
        assert_eq!(handle.outcome().await, RunOutcome::Completed { not_passed });
    }
}

/// A server that cannot be reached.
struct Unreachable;

#[async_trait]
impl ToolSource for Unreachable {
    async fn tools(
        &self,
        _: &ToolEnvironment,
        _: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError> {
        Err(ToolSourceError::Unavailable {
            source_name: "jira".into(),
            problem: "no answer".into(),
        })
    }
}

#[tokio::test]
async fn tools_that_cannot_be_reached_are_a_warning() {
    let bench = bench(vec![Turn::Say("hello")]);
    let core = builder(&bench.folder, &bench.database, Arc::new(User::default()))
        .integration(integration(&bench.script))
        .tools(Arc::new(Unreachable));
    let core = core.build().expect("the parts fit");
    let handle = core.start(request("hi").build()).await;
    let run = handle.expect("it starts without them").run();
    let warnings = warnings(&bench, run).await;
    assert_eq!(warnings, ["jira is not available: no answer"]);
}

#[test]
fn parts_that_do_not_fit_are_all_named() {
    let bench = bench(vec![]);
    let check = || Arc::new(crate::run::TasksDone::default());
    let core = builder(&bench.folder, &bench.database, bench.user.clone())
        .integration(integration(&bench.script))
        .integration(integration(&bench.script))
        .finish_check(check());
    let problems = core.build().err().expect("it is refused").problems;
    assert_eq!(problems.len(), 2, "{problems:?}");
}

#[tokio::test]
async fn a_run_that_lost_its_app_is_closed_before_the_next_one_and_when_its_chat_is_shown() {
    for is_shown in [true, false] {
        let (database, watch) = Watch::database();
        let broken = RunId(Uuid::from_u128(1));
        database.take(CHAT, broken).await.expect("it is free");
        let paused = database.append(broken, &RunEvent::Paused).await;
        paused.expect("memory works");
        watch.pass(LEASE_TIME);

        let bench = bench(vec![Turn::Say("hello")]);
        let core = builder(&bench.folder, &database, bench.user.clone());
        let core = core.integration(integration(&bench.script)).build();
        let core = core.expect("the parts fit");
        if is_shown {
            core.chat(CHAT).await.expect("it can be read");
        } else {
            let handle = core.start(request("hi").build()).await;
            handle.expect("the chat is free").outcome().await;
        }
        let events = core.events(broken, Sequence(1)).await;
        let end = RunEvent::Finished(RunOutcome::Interrupted);
        assert_eq!(events.expect("they can be read")[0].event, end);
    }
}
