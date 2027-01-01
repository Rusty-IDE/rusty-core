use super::{info, input, photo, thoughtful_reply, user};
use crate::{
    models::{
        formats::said::{said, Conversation, Said},
        Adjustments, HiddenThinking, SentPictures,
    },
    protocol::{
        CallId, Entry, EntryNumber, HistoryItem, JobId, JobInfo, JobKind, JobResult, ModelInput,
        Note, Reason, ToolOutcome, Undone,
    },
};

fn read(entry: Entry, expected: &Said<'_>) {
    let item = HistoryItem::Entry(entry);
    assert_eq!(said(&item).as_ref(), Ok(expected));
}

/// For a model that sees.
fn read_all<'a>(input: &'a ModelInput, adjustments: &Adjustments) -> Conversation<'a> {
    let mut info = info();
    info.can.see_pictures = true;
    Conversation::new(input, &info, adjustments).expect("it can be read")
}

/// What is read of each result, and how many pictures are seen with it.
fn results(conversation: &Conversation<'_>) -> Vec<(String, usize)> {
    let results = conversation.items.iter().filter_map(|said| match said {
        Said::ToolResult { text, pictures, .. } => Some((text.to_string(), pictures.len())),
        Said::User(_) | Said::Reply(_) => None,
    });
    results.collect()
}

#[test]
fn a_picture_that_is_not_sent_is_said_to_be_missing() {
    let input = input(vec![user("look"), photo("c1", "old"), photo("c2", "new")]);
    let sent = |pictures| {
        let adjustments = Adjustments {
            pictures,
            ..Adjustments::default()
        };
        results(&read_all(&input, &adjustments))
    };
    let seen = |text: &str| (text.to_owned(), 1);
    assert_eq!(sent(SentPictures::Send), [seen("old"), seen("new")]);
    let [old, new] = &sent(SentPictures::OnlyNewest)[..] else {
        panic!("two results");
    };
    assert!(old.0.contains("you cannot see") && old.1 == 0, "{old:?}");
    assert_eq!(*new, seen("new"));
    let none = sent(SentPictures::LeaveOut);
    let blind = Conversation::new(&input, &info(), &Adjustments::default());
    assert_eq!(results(&blind.expect("it can be read")), none);
    for (text, pictures) in none {
        assert!(text.contains("you cannot see") && pictures == 0, "{text}");
    }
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
        text: "text".into(),
        pictures: vec![],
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
        let items = read_all(&input, &Adjustments::default()).items;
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
    let conversation = read_all(&input, &Adjustments::default());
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
