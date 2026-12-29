//! What the reviewer is told about the work.

use crate::{
    goals::{reviewer_task, Evidence},
    protocol::{
        CheckCovers, CheckRanResult, Fact, FileVersion, GoalReview, GoalVerdict, OpenGoal,
        TaskItem, TaskState,
    },
    test_support::path,
};

fn ran(name: &str, result: CheckRanResult, covers: CheckCovers) -> Fact {
    Fact::CheckRan {
        name: name.into(),
        project: path("app"),
        result,
        covers,
    }
}

fn change(name: &str) -> Fact {
    Fact::FileChanged {
        path: path(name),
        version: FileVersion("1".into()),
    }
}

fn task(goal: &OpenGoal, facts: &[Fact]) -> String {
    let answer = "All good.";
    reviewer_task(&Evidence {
        goal,
        facts,
        answer,
    })
}

#[test]
fn it_reads_what_happened_and_how_old_it_is() {
    use {
        CheckCovers::{Everything, Part},
        CheckRanResult::{Failed, Passed},
    };
    let tasks = vec![TaskItem {
        text: "sessions".into(),
        state: TaskState::Cancelled,
    }];
    let facts = [
        change("a.txt"),
        ran("build", Passed, Everything),
        ran("test", Failed, Everything),
        Fact::TasksSet { tasks },
        change("b.txt"),
        ran("test", Passed, Part),
    ];
    let mut goal = OpenGoal {
        said: vec!["the goal".into(), "and a change".into()],
        ..OpenGoal::default()
    };
    goal.note(&facts);
    goal.add(GoalReview {
        verdict: GoalVerdict::Nearer,
        text: "The port is missing.".into(),
    });
    let told = task(&goal, &facts);
    for part in [
        "<goal>\nthe goal\n</goal>\nLater the user wrote:\n<message>\nand a change\n</message>",
        "changed more:\n- a.txt\n- b.txt\n\n",
        "- build in app: passed, before the last change of a file\n",
        "- test in app: passed, but looked only at a part\n",
        "- sessions (cancelled, so look whether the goal needs it)",
        "The last review:\nThe port is missing.",
        "<claim>\nAll good.\n</claim>",
        "Ask repo_health with at_least for everything the goal means",
    ] {
        assert!(told.contains(part), "{part}\n---\n{told}");
    }
}

#[test]
fn a_long_list_of_files_is_cut_and_an_empty_one_is_named() {
    let mut goal = OpenGoal::default();
    assert!(task(&goal, &[]).contains("changed more:\nNone.\n"));
    let facts: Vec<_> = (0..105)
        .map(|number| change(&format!("f{number}")))
        .collect();
    goal.note(&facts);
    let told = task(&goal, &facts);
    assert!(told.contains("- and 5 more\n"), "{told}");
}
