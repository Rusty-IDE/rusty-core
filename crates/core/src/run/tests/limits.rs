//! When a run has to stop by itself.

use std::{sync::Arc, time::Duration};

use chrono::TimeDelta;

use super::support::{bench, calls, done, ends_with, reply, says, Bench, Turn};
use crate::{
    protocol::{
        CallId, CompactionMethod, CompactionReport, Cost, Limits, Reason, RunEvent, RunId,
        RunOutcome, RunScope, SavedEvent, Sequence, StopReason, Timestamp, Tokens, Usage,
    },
    run::{what_is_left, InboxMessage},
};

fn limited(limits: Limits) -> Bench {
    let mut bench = bench();
    bench.pass.limits = limits;
    bench
}

fn reached(what: &str) -> RunOutcome {
    RunOutcome::LimitReached(Reason::new(format!("the limit of {what} is reached")))
}

fn costs(millionths: u64) -> Turn {
    let mut reply = reply("", &["edit"], StopReason::ToolCalls);
    reply.usage = Usage {
        cost: Some(Cost(millionths)),
        ..Usage::default()
    };
    Box::new(|_| Ok(reply))
}

#[tokio::test(start_paused = true)]
async fn each_limit_ends_the_run_before_the_next_turn() {
    let table: [(Limits, Vec<Turn>, &str); 3] = [
        (
            Limits {
                turns: Some(2),
                ..Limits::default()
            },
            vec![calls(&["edit"]), calls(&["edit"])],
            "2 turns",
        ),
        (
            Limits {
                tool_calls: Some(3),
                ..Limits::default()
            },
            vec![calls(&["edit", "no"]), calls(&["edit", "edit"])],
            "3 tool calls",
        ),
        (
            Limits {
                cost: Some(Cost(1_250_000)),
                ..Limits::default()
            },
            vec![costs(1_000_000), costs(250_000)],
            "$1.25",
        ),
    ];
    for (limits, turns, what) in table {
        assert_eq!(limited(limits).run(turns).await.end.outcome, reached(what));
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_is_an_answer_also_with_the_last_turn() {
    let limits = Limits {
        turns: Some(1),
        ..Limits::default()
    };
    let seen = limited(limits).run(vec![says("Done.")]).await;
    assert_eq!(seen.told(), ["reply: Done."]);
    assert_eq!(
        seen.end.outcome,
        RunOutcome::Completed {
            not_passed: Vec::new()
        }
    );
}

fn ten_minutes() -> Bench {
    let time = Some(Duration::from_secs(600));
    limited(Limits {
        time,
        ..Limits::default()
    })
}

#[tokio::test(start_paused = true)]
async fn the_time_limit_counts_work() {
    let mut bench = ten_minutes();
    let clock = bench.clock.clone();
    bench.work = Box::new(move |_, _| {
        clock.forward(Duration::from_secs(300));
        done("worked")
    });
    let seen = bench.run(vec![calls(&["edit"]), calls(&["edit"])]).await;
    assert_eq!(seen.end.outcome, reached("10 minutes"));
}

#[tokio::test(start_paused = true)]
async fn a_pause_holds_the_run_and_does_not_count() {
    let bench = ten_minutes();
    let (app, clock) = (bench.app.clone(), bench.clock.clone());
    let pauses = app.clone();
    let first: Turn = Box::new(move |_: &RunScope| {
        pauses.try_send(InboxMessage::Pause).expect("there is room");
        Ok(reply("", &["edit"], StopReason::ToolCalls))
    });
    let log = bench.log.clone();
    let user = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let started = Arc::clone(&log);
        let started = started
            .lock()
            .expect("no test panics here")
            .contains(&"start edit".into());
        clock.forward(Duration::from_secs(3_600));
        app.send(InboxMessage::Resume)
            .await
            .expect("the run goes on");
        started
    };
    let run = bench.run(vec![first, ends_with("Done.", &[], StopReason::Finished)]);
    let (seen, started) = tokio::join!(run, user);
    assert!(!started, "nothing starts during a pause");
    assert_eq!(seen.end.answer, "Done.");
    let paused = seen
        .events
        .iter()
        .position(|event| *event == RunEvent::Paused);
    let paused = paused.expect("it is saved");
    assert_eq!(seen.events[paused + 1], RunEvent::Resumed);
}

#[tokio::test(start_paused = true)]
async fn the_small_model_of_the_tools_costs_too() {
    // Two searches cost $1.00, and each is counted once.
    for (limit, outcome) in [
        (1_000_000, reached("$1.00")),
        (1_010_000, RunOutcome::Completed { not_passed: vec![] }),
    ] {
        let mut bench = limited(Limits {
            cost: Some(Cost(limit)),
            ..Limits::default()
        });
        let meter = bench.used_by_tools.clone();
        bench.work = Box::new(move |_, _| {
            meter.add(&Usage {
                cost: Some(Cost(500_000)),
                ..Usage::default()
            });
            done("found")
        });
        let turns = vec![calls(&["search"]), calls(&["search"]), says("Done.")];
        assert_eq!(bench.run(turns).await.end.outcome, outcome);
    }
}

#[tokio::test(start_paused = true)]
async fn shortening_the_conversation_costs_too() {
    let cost = Some(Cost(1_000_000));
    let mut bench = limited(Limits {
        cost,
        ..Limits::default()
    });
    let report = CompactionReport {
        before: Tokens(9),
        after: Tokens(1),
        entries: 3,
        kept: 0,
        usage: Usage {
            cost,
            ..Usage::default()
        },
        method: CompactionMethod::Summary,
    };
    bench.compaction = Some(report.clone());
    let seen = bench.run(vec![calls(&["edit"])]).await;
    assert_eq!(seen.end.outcome, reached("$1.00"));
    assert_eq!(seen.events[0], RunEvent::Compacted(report));
}

#[tokio::test(start_paused = true)]
async fn the_model_is_told_about_its_last_turn() {
    let turns = Some(2);
    let bench = limited(Limits {
        turns,
        ..Limits::default()
    });
    let seen = bench.run(vec![calls(&["edit"]), says("Done.")]).await;
    let told = seen.told();
    assert_eq!(told.len(), 4, "{told:?}");
    assert!(told[2].contains("last_turn"), "{told:?}");
}

#[tokio::test(start_paused = true)]
async fn sub_agents_cost_too() {
    let cost = Some(Cost(1_000_000));
    let mut bench = limited(Limits {
        cost,
        ..Limits::default()
    });
    let meter = bench.used_by_agents.clone();
    bench.work = Box::new(move |_, _| {
        meter.add(&Usage {
            cost: Some(Cost(1_000_000)),
            ..Usage::default()
        });
        done("asked")
    });
    let seen = bench.run(vec![calls(&["edit"])]).await;
    assert_eq!(seen.end.outcome, reached("$1.00"));
    assert_eq!(seen.end.used.cost, cost);
}

fn at(seconds: i64, event: RunEvent) -> SavedEvent {
    SavedEvent {
        sequence: Sequence(1),
        at: Timestamp::UNIX_EPOCH + TimeDelta::seconds(seconds),
        event,
    }
}

#[test]
fn what_is_left_is_counted_from_the_events() {
    let usage = Usage {
        cost: Some(Cost(10)),
        ..Usage::default()
    };
    let replied = RunEvent::ModelReplied {
        usage: usage.clone(),
        stop: StopReason::Finished,
    };
    let finished = RunEvent::ToolFinished {
        call: CallId("c1".into()),
        facts: Vec::new(),
        worked: None,
    };
    let agent = RunEvent::AgentFinished {
        run: RunId(uuid::Uuid::nil()),
        outcome: RunOutcome::Cancelled,
        usage: usage.clone(),
    };
    let events = [
        at(100, replied),
        at(110, RunEvent::Paused),
        at(150, RunEvent::Resumed),
        at(150, finished),
        at(150, agent),
        at(150, RunEvent::ToolsAskedModel { usage }),
    ];
    let limits = Limits {
        turns: Some(5),
        tool_calls: Some(1),
        time: Some(Duration::from_secs(60)),
        cost: Some(Cost(100)),
    };
    let left = Limits {
        turns: Some(4),
        tool_calls: Some(0),
        time: Some(Duration::from_secs(40)),
        cost: Some(Cost(70)),
    };
    let now = Timestamp::UNIX_EPOCH + TimeDelta::seconds(160);
    assert_eq!(what_is_left(&limits, &events, now), left);
}
