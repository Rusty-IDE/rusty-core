//! Runs that work on a goal, with a reviewer that says what a test wrote down.

use super::support::{bench, changed, done_with, from_user, message, says, Bench, Seen, Turn};
use crate::{
    protocol::{
        AgentAnswer, AgentNotStarted, CheckName, CheckReport, CheckResult, Entry, Fact, GoalChange,
        GoalVerdict, OpenGoal, Reason, RunEvent, RunOutcome, TaskItem, TaskState,
    },
    run::TasksDone,
};
use std::sync::Arc;

fn answer(text: &str) -> Result<AgentAnswer, AgentNotStarted> {
    Ok(AgentAnswer {
        outcome: completed(&[]),
        text: text.into(),
    })
}

fn completed(not_passed: &[&str]) -> RunOutcome {
    let names = not_passed.iter().map(|name| CheckName((*name).into()));
    RunOutcome::Completed {
        not_passed: names.collect(),
    }
}

/// A run on a new goal, and a reviewer with these answers.
fn with_goal(answers: Vec<Result<AgentAnswer, AgentNotStarted>>) -> Bench {
    let mut bench = bench();
    bench.pass.goal = Some(OpenGoal::default());
    *bench.reviewer.answers.lock().expect("no test panics here") = answers.into();
    bench
}

fn says_done(times: usize) -> Vec<Turn> {
    (0..times).map(|_| says("done")).collect()
}

/// The verdict of each review the chat holds.
fn verdicts(seen: &Seen) -> Vec<GoalVerdict> {
    let reviews = seen.entries.iter().filter_map(|entry| {
        if let Entry::Goal(GoalChange::Reviewed(review)) = entry {
            Some(review.verdict)
        } else {
            None
        }
    });
    reviews.collect()
}

/// Why the reviews did not work, as the events say it.
fn not_worked(seen: &Seen) -> Vec<CheckReport> {
    let reports = seen.events.iter().filter_map(|event| {
        if let RunEvent::FinishChecked(reports) = event {
            Some(reports.clone())
        } else {
            None
        }
    });
    let reports = reports.flatten();
    reports
        .filter(|report| report.result != CheckResult::Passed)
        .collect()
}

#[tokio::test]
async fn the_agent_goes_on_until_the_reviewer_says_that_it_is_done() {
    let bench = with_goal(vec![
        answer("The port is missing.\nVERDICT: nearer"),
        answer("All is there.\nVERDICT: done"),
    ]);
    let reviewer = bench.reviewer.clone();
    let seen = bench.run(vec![says("I did it"), says("Now I did")]).await;
    assert_eq!(seen.end.outcome, completed(&[]));
    assert_eq!(seen.end.answer, "Now I did");
    assert_eq!(verdicts(&seen), [GoalVerdict::Nearer, GoalVerdict::Done]);
    let told = seen.events.iter().filter_map(|event| {
        if let RunEvent::GoalReviewed(review) = event {
            Some(&review.text[..])
        } else {
            None
        }
    });
    let told: Vec<_> = told.collect();
    assert_eq!(told, ["The port is missing.", "All is there."]);

    let tasks = reviewer.tasks.lock().expect("no test panics here");
    for part in ["<goal>\ndo it\n</goal>", "I did it", "first review"] {
        assert!(tasks[0].contains(part), "{part}: {}", tasks[0]);
    }
    assert!(tasks[1].contains("The last review:\nThe port is missing."));
}

#[tokio::test]
async fn three_reviews_without_progress_end_the_run() {
    let stuck = || answer("Nothing new.\nVERDICT: not nearer");
    let bench = with_goal(vec![
        stuck(),
        stuck(),
        answer("Better.\nVERDICT: nearer"),
        stuck(),
        stuck(),
        stuck(),
    ]);
    let seen = bench.run(says_done(6)).await;
    let why = "3 reviews in a row found the goal no nearer. The last one: Nothing new.";
    assert_eq!(seen.end.outcome, RunOutcome::Stopped(Reason::new(why)));
}

#[tokio::test]
async fn a_message_of_the_user_begins_the_count_again() {
    let stuck = || answer("Nothing new.\nVERDICT: not nearer");
    let mut bench = with_goal(vec![stuck(), stuck(), answer("Good.\nVERDICT: done")]);
    let goal = bench.pass.goal.as_mut().expect("it has one");
    goal.said.push("the goal".into());
    goal.stuck = 2;
    let reviewer = bench.reviewer.clone();
    let app = bench.app.clone();
    let sends: Turn = Box::new(move |scope| {
        let sent = app.try_send(from_user(1, "without tests"));
        sent.expect("there is room");
        says("done")(scope)
    });
    let seen = bench
        .run(vec![sends, says("done"), says("done"), says("done")])
        .await;
    assert_eq!(seen.end.outcome, completed(&[]));
    let tasks = reviewer.tasks.lock().expect("no test panics here");
    for part in ["the goal", "do it", "without tests"] {
        assert!(tasks[0].contains(part), "{part}: {}", tasks[0]);
    }
}

#[tokio::test]
async fn only_the_reviewer_can_say_that_the_user_is_needed() {
    let bench = with_goal(vec![answer("The password.\nVERDICT: blocked")]);
    let seen = bench.run(says_done(1)).await;
    assert_eq!(seen.end.outcome, completed(&["goal_reached"]));
    assert_eq!(verdicts(&seen), [GoalVerdict::Blocked]);
}

#[tokio::test]
async fn a_review_that_does_not_work_ends_the_run_and_leaves_the_goal_open() {
    let limit = Ok(AgentAnswer {
        outcome: RunOutcome::Failed(Reason::new("no net")),
        text: "I began".into(),
    });
    let refused = Err(AgentNotStarted(Reason::new("no net")));
    for answer in [limit, refused] {
        let seen = with_goal(vec![answer]).run(says_done(1)).await;
        assert_eq!(seen.end.outcome, completed(&["goal_reached"]));
        assert_eq!(verdicts(&seen), []);
        let report = CheckReport {
            check: CheckName("goal_reached".into()),
            result: CheckResult::CouldNotRun(Reason::new("no net")),
        };
        assert_eq!(not_worked(&seen), [report]);
    }
}

#[tokio::test]
async fn the_reviewer_is_asked_after_the_other_checks_had_their_rounds() {
    let mut bench = with_goal(vec![
        answer("Do the task.\nVERDICT: nearer"),
        answer("It is not needed.\nVERDICT: done"),
    ]);
    bench.checks = vec![Arc::new(TasksDone::default())];
    bench.work = Box::new(|_, _| {
        let task = TaskItem {
            text: "a task".into(),
            state: TaskState::Open,
        };
        let tasks = vec![task];
        done_with("set", vec![Fact::TasksSet { tasks }, changed("a.txt")])
    });
    let reviewer = bench.reviewer.clone();
    let mut turns = vec![super::support::calls(&["task_list"])];
    // The first 3 rounds, one more because a file changed, and 3 again after the review.
    turns.extend(says_done(20));
    let seen = bench.run(turns).await;
    assert_eq!(seen.end.outcome, completed(&["tasks_done"]));
    let sent_back = seen.told().into_iter();
    let sent_back = sent_back.filter(|line| line.starts_with("advice tasks_done"));
    assert_eq!(sent_back.count(), 6);
    let tasks = reviewer.tasks.lock().expect("no test panics here");
    assert_eq!(tasks.len(), 2);
    for part in ["- a.txt", "- a task (open)"] {
        assert!(tasks[0].contains(part), "{part}: {}", tasks[0]);
    }
}

#[tokio::test]
async fn nobody_reviews_a_goal_that_is_reached_or_a_chat_without_one() {
    let mut reached = with_goal(Vec::new());
    let mut goal = OpenGoal::default();
    goal.hear(&message("the goal"));
    goal.add(crate::protocol::GoalReview {
        verdict: GoalVerdict::Done,
        text: String::new(),
    });
    reached.pass.goal = Some(goal);
    for bench in [reached, bench()] {
        let seen = bench.run(says_done(1)).await;
        assert_eq!(seen.end.outcome, completed(&[]));
    }
}
