//! Building an input.

use super::support::{calls, long, result, says, says_after, skills, texts, user, Talk};
use crate::test_support::model;
use crate::{
    context::{compose::LearnedWindows, conversation::undone},
    protocol::{
        AskedBy, ContextError, Entry, EntryNumber, JobId, JobInfo, JobKind, JobResult, Note,
        PartName, PartOutcome, Reason, Reply, ReplyPart, Section, StopReason, Timeout, Tokens,
        TooLong, ToolName, ToolOutcome, ToolSpec, Usage,
    },
    test_support::fake_model,
};

async fn talk(window: u64) -> Talk {
    Talk::new(window, fake_model::says("a summary")).await
}

#[tokio::test]
async fn the_order_is_prompt_then_skill_then_history_then_what_changes() {
    let mut talk = talk(100_000).await;
    talk.selection.skills = Some(skills("build", "build"));
    talk.selection.parts = vec![Section {
        name: PartName("open-file".into()),
        text: "a.rs is open".into(),
    }];
    talk.reopen().await;
    talk.add(user("hello")).await;
    let built = talk.next().await;
    let names: Vec<_> = built
        .report
        .parts
        .iter()
        .map(|part| part.name.0.as_str())
        .collect();
    assert_eq!(names[0], "role");
    assert_eq!(
        names[names.len() - 4..],
        ["skill", "tools", "history", "open-file"]
    );
    let last = built.input.instructions.last().expect("there is a skill");
    assert_eq!(last.text, "The skill \"build\":\nHow to build.");
    assert_eq!(built.input.changing[0].text, "a.rs is open");
    assert_eq!(texts(&built), ["user: hello"]);
}

#[tokio::test]
async fn a_part_whose_tool_is_missing_is_reported_and_not_sent() {
    let mut talk = talk(100_000).await;
    let built = talk.next().await;
    let checking = built
        .report
        .parts
        .iter()
        .find(|part| part.name.0 == "checking");
    let checking = checking.expect("it is reported");
    assert!(matches!(&checking.outcome, PartOutcome::LeftOut(why) if why.0.contains("run_check")));
    assert!(built
        .input
        .instructions
        .iter()
        .all(|part| part.name.0 != "checking"));
    let sent = built
        .report
        .parts
        .iter()
        .filter(|part| part.outcome == PartOutcome::Included);
    assert_eq!(
        built.report.total.0,
        sent.map(|part| part.size.0).sum::<u64>()
    );
}

#[tokio::test]
async fn an_unknown_context_is_an_error() {
    let mut talk = talk(100_000).await;
    talk.selection.name.0 = "other".into();
    talk.reopen().await;
    let error = talk.try_next().await.expect_err("there is none");
    assert!(error.to_string().contains("other"));
}

#[tokio::test]
async fn the_size_is_what_the_provider_said_and_what_came_after() {
    let mut talk = talk(100_000).await;
    talk.add_all([
        user("hello"),
        says_after("hi", 40_000),
        user(&"x".repeat(35)),
    ])
    .await;
    let report = talk.next().await.report;
    assert_eq!(
        (report.total, report.window),
        (Tokens(40_010), Tokens(100_000))
    );
    let Entry::Reply(mut reply) = says_after("", 50_000) else {
        unreachable!("it is a reply")
    };
    reply.usage.output = Some(Tokens(300));
    talk.add(Entry::Reply(reply)).await;
    assert_eq!(talk.next().await.report.total, Tokens(50_300));
}

#[tokio::test]
async fn the_history_has_its_own_size_even_when_the_provider_counts_less() {
    let mut talk = talk(100_000).await;
    talk.add_all([user(&"x".repeat(350)), says_after("hi", 5)])
        .await;
    let report = talk.next().await.report;
    let history = report.parts.iter().find(|part| part.name.0 == "history");
    assert_eq!(history.expect("it is reported").size, Tokens(101));
    assert!(report.total < Tokens(101), "{:?}", report.total);
}

#[tokio::test]
async fn an_input_that_almost_fills_the_window_is_refused() {
    let mut talk = talk(100_000).await;
    talk.add_all([user("go"), says(&"x".repeat(33_000))]).await;
    let size = talk.next().await.report.total;
    talk.pin(2).await;
    talk.info.context_window = Tokens(size.0 * 100 / 97);
    assert_eq!(talk.try_next().await, Err(ContextError::DoesNotFit));
}

fn check_tool() -> ToolSpec {
    ToolSpec {
        name: ToolName("run_check".into()),
        description: "Checks.".into(),
        arguments: serde_json::Value::Null,
        access: Vec::new(),
        extra_access: Vec::new(),
        timeout: Timeout::After(std::time::Duration::from_secs(1)),
        old_names: Vec::new(),
    }
}

#[tokio::test]
async fn the_report_names_what_changed() {
    let mut talk = talk(100_000).await;
    talk.add_all([user("hello"), says("hi")]).await;
    talk.next().await;
    let undoing = undone(
        &talk.saved().await,
        EntryNumber(2),
        Reason::new("it failed"),
        Vec::new(),
    );
    talk.add(undoing).await;
    assert_eq!(
        talk.next().await.report.changed,
        [PartName("history".into())]
    );
    talk.tools = vec![check_tool()];
    let changed = talk.next().await.report.changed;
    let names: Vec<_> = changed.iter().map(|part| part.0.as_str()).collect();
    assert_eq!(names, ["instructions", "tools"]);
}

#[tokio::test]
async fn a_history_that_only_grows_is_not_a_change() {
    let mut talk = talk(100_000).await;
    talk.add(user("hello")).await;
    assert!(talk.next().await.report.changed.is_empty());
    talk.add(says("hi")).await;
    assert!(talk.next().await.report.changed.is_empty());
}

#[tokio::test]
async fn a_call_without_a_result_gets_one() {
    let mut talk = talk(100_000).await;
    talk.add_all([
        user("go"),
        calls(&["a", "b"]),
        result("a", "one", vec![]),
        user("and?"),
    ])
    .await;
    let built = texts(&talk.next().await);
    assert_eq!(built[..3], ["user: go", "agent: a,b", "a: one"]);
    assert!(built[3].starts_with("b: It was interrupted"));
    assert_eq!(built[4], "user: and?");
    talk.add(calls(&["c"])).await;
    let built = texts(&talk.next().await);
    assert!(built[6].starts_with("c: It was interrupted"));
}

#[tokio::test]
async fn the_model_is_told_that_a_reply_was_stopped() {
    let mut talk = talk(100_000).await;
    talk.add(Entry::Reply(Reply {
        parts: vec![ReplyPart::Text("I will".into())],
        stop: StopReason::Stopped,
        usage: Usage::default(),
        keep: None,
    }))
    .await;
    assert_eq!(
        texts(&talk.next().await),
        ["agent: I will[The user stopped this reply here.]"]
    );
}

#[tokio::test]
async fn the_reply_gets_the_room_that_is_left() {
    let mut talk = talk(10_000).await;
    talk.info.max_output = Tokens(4_000);
    talk.add_all([user("hello"), says_after("", 5_000)]).await;
    assert_eq!(talk.next().await.input.settings.max_output, None);
    talk.add(says_after("", 7_000)).await;
    assert_eq!(
        talk.next().await.input.settings.max_output,
        Some(Tokens(3_000))
    );
}

#[tokio::test]
async fn a_refused_input_becomes_smaller_and_the_limit_is_remembered() {
    let mut talk = talk(100_000).await;
    talk.add_all([
        user("hello"),
        calls(&["a"]),
        result("a", &long("r", 70_000), vec![]),
    ])
    .await;
    let refused = talk.next().await;
    assert!(refused.compaction.is_none());
    talk.too_long = Some(TooLong {
        limit: Some(Tokens(200_000)),
    });
    let next = talk.next().await;
    assert!(next.report.total < refused.report.total);
    let learned = &talk.contexts.windows;
    assert_eq!(learned.window(&model(), &talk.info), refused.report.total);
}

#[test]
fn a_learned_limit_only_goes_down() {
    let learned = LearnedWindows::default();
    let mut info = crate::protocol::Model::info(fake_model::says("").as_ref()).clone();
    info.context_window = Tokens(100);
    assert_eq!(learned.window(&model(), &info), Tokens(100));
    learned.learn(&model(), Tokens(50));
    learned.learn(&model(), Tokens(70));
    assert_eq!(learned.window(&model(), &info), Tokens(50));
    info.context_window = Tokens(40);
    assert_eq!(learned.window(&model(), &info), Tokens(40));
}

#[tokio::test]
async fn the_result_of_a_job_is_a_part_of_the_size() {
    let mut talk = talk(100_000).await;
    let before = talk.next().await.report.total.0;
    talk.add(Entry::JobFinished(JobResult {
        info: JobInfo {
            job: JobId(1),
            label: "cargo test".into(),
            kind: JobKind::Ends,
        },
        outcome: ToolOutcome::Done {
            text: "x".repeat(700),
            facts: Vec::new(),
        },
    }))
    .await;
    assert_eq!(talk.next().await.report.total.0, before + 200);
}

#[tokio::test]
async fn only_the_first_answer_to_a_message_was_asked_by_the_user() {
    let mut talk = talk(100_000).await;
    assert_eq!(talk.next().await.input.asked_by, AskedBy::Agent);
    talk.add(user("hello")).await;
    let note = Note {
        name: "tests".into(),
        text: "Run them.".into(),
        reason: Reason::new("asked"),
    };
    talk.add(Entry::Advice(note)).await;
    assert_eq!(talk.next().await.input.asked_by, AskedBy::User);
    talk.add(calls(&["read"])).await;
    talk.add(result("read", "text", vec![])).await;
    assert_eq!(talk.next().await.input.asked_by, AskedBy::Agent);
}
