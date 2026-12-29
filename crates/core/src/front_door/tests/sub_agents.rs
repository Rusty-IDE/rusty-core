//! Runs that start other agents. The model of every agent follows the same script, one turn after the other.

use std::{sync::Arc, time::Duration};

use serde_json::{json, Value};
use tokio::sync::Notify;

use super::support::{
    bench, builder, change, integration_named, named, request, rest, until, Bench, Turn, CHAT,
};
use crate::{
    protocol::{
        AskedBy, ConversationId, Cost, Entry, HistoryItem, Limits, Mode, ModelChoice, ModelInput,
        RunEvent, RunOutcome, RunPass, Sequence, ToolOutcome,
    },
    session::DeleteError,
};

const TASK: &str = "What does a.txt say?";

fn task() -> (&'static str, Value) {
    ("start_agent", json!({ "task": TASK }))
}

fn start_agent() -> Turn {
    Turn::Calls(vec![task()])
}

fn read() -> Turn {
    Turn::Call("read_file", json!({ "path": "a.txt" }))
}

fn input(bench: &Bench, number: usize) -> ModelInput {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    inputs[number].clone()
}

fn inputs(bench: &Bench) -> usize {
    bench.script.inputs.lock().expect("no crash holds it").len()
}

/// Waits until it was, this many times by all agents together.
async fn model_was_asked(bench: &Bench, times: usize) {
    while inputs(bench) < times {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// What the model of this chat read about its calls.
async fn results(bench: &Bench, chat: ConversationId) -> Vec<String> {
    let chat = bench.core.chat(chat).await.expect("it can be read");
    let results = chat.entries.into_iter().filter_map(|saved| {
        let Entry::ToolResult { outcome, .. } = saved.entry else {
            return None;
        };
        match outcome {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => Some(text),
            ToolOutcome::Stopped { .. } => Some("stopped".into()),
        }
    });
    results.collect()
}

/// The conversation of every agent that was started.
fn started(events: &[RunEvent]) -> Vec<ConversationId> {
    let chats = events.iter().filter_map(|event| {
        if let RunEvent::AgentStarted { conversation, .. } = event {
            Some(*conversation)
        } else {
            None
        }
    });
    chats.collect()
}

/// How every agent ended, and what it cost.
fn finished(events: &[RunEvent]) -> Vec<(RunOutcome, Option<Cost>)> {
    let ends = events.iter().filter_map(|event| {
        if let RunEvent::AgentFinished { outcome, usage, .. } = event {
            Some((outcome.clone(), usage.cost))
        } else {
            None
        }
    });
    ends.collect()
}

/// The pass of the first agent that was started.
async fn pass_of_agent(bench: &Bench, events: &[RunEvent]) -> RunPass {
    let run = events.iter().find_map(|event| {
        if let RunEvent::AgentStarted { run, .. } = event {
            Some(*run)
        } else {
            None
        }
    });
    let run = run.expect("one was started");
    let events = bench.core.events(run, Sequence(0)).await;
    let RunEvent::LetIn(pass) = &events.expect("they can be read")[0].event else {
        panic!("the pass is first");
    };
    (**pass).clone()
}

fn completed() -> RunOutcome {
    let not_passed = Vec::new();
    RunOutcome::Completed { not_passed }
}

#[tokio::test]
async fn it_works_alone_and_only_its_answer_comes_back() {
    let bench = bench(vec![
        start_agent(),
        read(),
        Turn::Say("It says one."),
        Turn::Say("done"),
    ]);
    let events = bench.run(request("look")).await;
    assert_eq!(events.last(), Some(&RunEvent::Finished(completed())));
    assert_eq!(finished(&events), [(completed(), None)]);
    assert_eq!(results(&bench, CHAT).await, ["It says one."]);

    let first = input(&bench, 1);
    let [HistoryItem::Entry(Entry::User(message))] = &first.history[..] else {
        panic!("it knows more than the task: {:?}", first.history);
    };
    assert_eq!(*message, super::support::message(TASK));
    assert_eq!(first.asked_by, AskedBy::Agent);
    let told = format!("{:?}", first.instructions);
    assert!(told.contains("You work for another agent"), "{told}");
    let tools: Vec<_> = first.tools.iter().map(|tool| &tool.name.0[..]).collect();
    let read_only = ["read_file", "list_files", "search_codebase", "read_output"];
    assert_eq!(tools[..4], read_only);
    for tool in ["apply_changes", "run_command", "start_agent", "task_list"] {
        assert!(!tools.contains(&tool), "{tools:?}");
    }
}

#[tokio::test]
async fn its_chat_is_not_listed_and_is_deleted_with_that_of_its_parent() {
    let bench = bench(vec![start_agent(), Turn::Say("one"), Turn::Say("done")]);
    let events = bench.run(request("look")).await;
    let agent = started(&events)[0];
    let listed = bench.core.chats().await.expect("they can be read");
    assert_eq!(listed.len(), 1);
    let entries = || async {
        let chat = bench.core.chat(agent).await;
        chat.expect("it can be read").entries.len()
    };
    assert_eq!(entries().await, 2);
    bench.core.delete_chat(CHAT).await.expect("it is free");
    assert_eq!(entries().await, 0);
}

#[tokio::test]
async fn several_work_at_the_same_time_but_not_more_than_four() {
    let go_on = Arc::new(Notify::new());
    let waits = || Turn::WaitFor(go_on.clone(), "found");
    let mut turns = vec![Turn::Calls(vec![task(), task(), task(), task(), task()])];
    turns.extend([waits(), waits(), waits(), waits(), Turn::Say("found")]);
    turns.push(Turn::Say("done"));
    let bench = bench(turns);
    let mut handle = bench.start("look").await.expect("it is let in");
    model_was_asked(&bench, 5).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(inputs(&bench), 5, "the fifth agent has to wait");
    for _ in 0..4 {
        go_on.notify_one();
    }
    let events = rest(&mut handle).await;
    assert_eq!(finished(&events).len(), 5);
    assert_eq!(results(&bench, CHAT).await, ["found"; 5]);
}

#[tokio::test]
async fn it_can_be_followed_and_stops_with_its_parent() {
    let waits = Turn::WaitFor(Arc::new(Notify::new()), "never");
    let bench = bench(vec![start_agent(), waits]);
    let mut handle = bench.start("look").await.expect("it is let in");
    let is_started = |event: &RunEvent| matches!(event, RunEvent::AgentStarted { .. });
    let agent = started(&[until(&mut handle, is_started).await])[0];
    let follow = || bench.core.active_run(agent, Sequence(0));
    let followed = follow().await.expect("it can be read");
    let mut followed = followed.expect("it works");
    until(&mut followed, |event| {
        matches!(event, RunEvent::InputBuilt(_))
    })
    .await;
    let refused = bench.core.delete_chat(CHAT).await;
    assert_eq!(refused, Err(DeleteError::InUse { by: handle.run() }));

    handle.cancel();
    let events = rest(&mut handle).await;
    assert_eq!(finished(&events), [(RunOutcome::Cancelled, None)]);
    let last = events.last();
    assert_eq!(last, Some(&RunEvent::Finished(RunOutcome::Cancelled)));
    assert_eq!(followed.outcome().await, RunOutcome::Cancelled);
    assert!(follow().await.expect("it can be read").is_none());
}

#[tokio::test]
async fn stopping_only_the_agent_leaves_its_parent_working() {
    let waits = Turn::WaitFor(Arc::new(Notify::new()), "never");
    let bench = bench(vec![start_agent(), waits, Turn::Say("done")]);
    let mut handle = bench.start("look").await.expect("it is let in");
    let is_started = |event: &RunEvent| matches!(event, RunEvent::AgentStarted { .. });
    let agent = started(&[until(&mut handle, is_started).await])[0];
    let followed = bench.core.active_run(agent, Sequence(0)).await;
    let followed = followed.expect("it can be read").expect("it works");
    model_was_asked(&bench, 2).await;
    followed.cancel();
    assert_eq!(handle.outcome().await, completed());
    let result = results(&bench, CHAT).await.remove(0);
    assert!(result.contains("the user stopped it"), "{result}");
}

#[tokio::test]
async fn what_it_costs_counts_for_its_parent() {
    // Only the small model costs something, 5 for each answer.
    let turns = vec![start_agent(), Turn::Say("one")];
    let bench = bench(turns);
    let core = builder(&bench.folder, &bench.database, bench.user.clone());
    let core = core.integration(integration_named("own", &bench.script));
    let bench = Bench {
        core: core.build().expect("the parts fit"),
        ..bench
    };
    let limits = Limits {
        cost: Some(Cost(5)),
        ..Limits::default()
    };
    let mut recipe = request("look").limits(limits).build();
    recipe.models = ModelChoice::One(named("own", "small"));
    let mut handle = bench.core.start(recipe).await.expect("it is let in");
    let events = rest(&mut handle).await;
    assert_eq!(finished(&events), [(completed(), Some(Cost(5)))]);
    let Some(RunEvent::Finished(RunOutcome::LimitReached(why))) = events.last() else {
        panic!("{:?}", events.last());
    };
    assert_eq!(why.0, "the limit of $0.01 is reached");
    // It is saved with the run of the agent, and not a second time.
    let asked = |event: &RunEvent| matches!(event, RunEvent::ToolsAskedModel { .. });
    assert!(!events.iter().any(asked));
}

#[tokio::test]
async fn it_gets_at_most_forty_turns_or_what_is_left() {
    for (turns, left) in [(None, 40), (Some(3), 2), (Some(100), 40)] {
        let bench = bench(vec![start_agent(), Turn::Say("one"), Turn::Say("done")]);
        let limits = Limits {
            turns,
            ..Limits::default()
        };
        let events = bench.run(request("look").limits(limits)).await;
        let pass = pass_of_agent(&bench, &events).await;
        assert_eq!(pass.limits.turns, Some(left));
    }
}

#[tokio::test]
async fn it_sees_drafts_and_leaves_the_work_of_its_parent_open() {
    let waits = Turn::WaitFor(Arc::new(Notify::new()), "never");
    let bench = bench(vec![
        change(),
        start_agent(),
        read(),
        Turn::Say("two"),
        waits,
    ]);
    let recipe = request("change it").mode(Mode::Virtual).build();
    let mut handle = bench.core.start(recipe).await.expect("it is let in");
    let is_finished = |event: &RunEvent| matches!(event, RunEvent::AgentFinished { .. });
    until(&mut handle, is_finished).await;
    let read = format!("{:?}", input(&bench, 3).history);
    assert!(read.contains("two"), "{read}");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));

    handle.cancel();
    handle.outcome().await;
    let open = bench.core.open_changes(CHAT).await.expect("no run works");
    assert_eq!(open.expect("the draft waits").files.len(), 1);
    let kept = bench.folder.path().join(".rusty/chats/changes");
    let kept = std::fs::read_dir(kept).expect("the draft is there");
    assert_eq!(kept.count(), 1, "the agent has no changes of its own");
}
