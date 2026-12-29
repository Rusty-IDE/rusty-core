use super::{input, thoughtful_reply, user};
use crate::{
    models::{
        formats::said::{said, Conversation, Said},
        Adjustments, HiddenThinking,
    },
    protocol::{
        CallId, Entry, EntryNumber, HistoryItem, JobId, JobInfo, JobKind, JobResult, Note, Reason,
        ToolOutcome, Undone,
    },
};

fn read(entry: Entry, expected: &Said<'_>) {
    let item = HistoryItem::Entry(entry);
    assert_eq!(said(&item).as_ref(), Ok(expected));
}

#[test]
fn notes_and_jobs_are_told_from_the_user() {
    let note = Note {
        name: "tests".into(),
        text: "Run them.".into(),
        reason: Reason::new("asked"),
    };
    let user = |text: &str| Said::User(text.into());
    let expected = user("<note name=\"tests\">\nRun them.\n</note>");
    read(Entry::Advice(note), &expected);
    let job = JobResult {
        info: JobInfo {
            job: JobId(1),
            label: "build".into(),
            kind: JobKind::Ends,
        },
        outcome: ToolOutcome::Stopped { facts: vec![] },
    };
    let expected = "<background_job name=\"build\">\nStopped before it ended.\n</background_job>";
    read(Entry::JobFinished(job), &user(expected));
    let summary = HistoryItem::Summary("before".into());
    let expected = "<earlier_conversation>\nbefore\n</earlier_conversation>";
    assert_eq!(said(&summary), Ok(user(expected)));
}

#[test]
fn a_result_belongs_to_its_call() {
    let call = CallId("c".into());
    let outcome = ToolOutcome::Done {
        text: "text".into(),
        facts: vec![],
    };
    let result = Entry::ToolResult {
        call: call.clone(),
        outcome,
    };
    let expected = Said::ToolResult {
        call: &call,
        text: "text",
    };
    read(result, &expected);
}

#[test]
fn an_entry_that_nobody_can_read_is_refused() {
    let undone = Entry::Undone(Undone {
        first: EntryNumber(1),
        why: Reason::new("broken"),
        commands: vec![],
        left: vec![],
    });
    assert!(said(&HistoryItem::Entry(undone)).is_err());
}

#[test]
fn the_facts_stay_after_the_latest_message_of_the_user() {
    let facts = Said::User("<current name=\"todos\">\none open\n</current>".into());
    let place = |history| {
        let input = input(history);
        let items = Conversation::new(&input).expect("it can be read").items;
        items.iter().position(|item| *item == facts)
    };
    let reply = thoughtful_reply;
    let summary = || HistoryItem::Summary("before".into());
    assert_eq!(place(vec![]), Some(0));
    assert_eq!(place(vec![user("one")]), Some(1));
    assert_eq!(
        place(vec![user("one"), reply(), user("two"), reply()]),
        Some(3)
    );
    assert_eq!(place(vec![summary(), reply()]), Some(2));
}

#[test]
fn refused_thinking_is_first_kept_since_the_latest_message() {
    let input = input(vec![
        user("one"),
        thoughtful_reply(),
        user("two"),
        thoughtful_reply(),
    ]);
    let conversation = Conversation::new(&input).expect("it can be read");
    let sent = |hidden_thinking| {
        let adjustments = Adjustments {
            hidden_thinking,
            ..Adjustments::default()
        };
        [1, 4].map(|reply| conversation.sends_thinking(reply, &adjustments))
    };
    assert_eq!(sent(HiddenThinking::Send), [true, true]);
    assert_eq!(sent(HiddenThinking::SinceRequest), [false, true]);
    assert_eq!(sent(HiddenThinking::LeaveOut), [false, false]);
}
