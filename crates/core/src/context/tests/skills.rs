//! The skills of a chat.

use std::collections::BTreeMap;

use super::support::{opened, result, skills, texts, user, Talk};
use crate::{
    context::compose::work_notes,
    protocol::{
        DoneStep, Entry, EntryNumber, Fact, MessagePart, Reason, SkillName, StepEnd, ToolName,
        Undone, UserMessage,
    },
    test_support::fake_model,
};

async fn talk() -> Talk {
    Talk::new(100_000, fake_model::says("a summary")).await
}

/// Starts the next run with these skills, and gives the entries it began with.
async fn begin(talk: &mut Talk, chosen: &str, open: &str) -> Vec<Entry> {
    let before = talk.saved().await.len();
    talk.selection.skills = Some(skills(chosen, open));
    talk.reopen().await;
    let request = UserMessage {
        parts: vec![MessagePart::Text("go on".into())],
    };
    talk.chat.begin(request).await.expect("memory works");
    let added = talk.saved().await.split_off(before);
    added.into_iter().map(|saved| saved.entry).collect()
}

/// The chosen and the open one.
async fn now(talk: &Talk) -> (String, String) {
    let stored = talk.store_now().await;
    let skills = stored.skills();
    (skills.chosen.0, skills.open.0)
}

fn pair(chosen: &str, open: &str) -> (String, String) {
    (chosen.into(), open.into())
}

#[tokio::test]
async fn the_choice_of_the_user_is_added_once_and_closes_what_the_model_opened() {
    let mut talk = talk().await;
    assert_eq!(begin(&mut talk, "build", "build").await, [user("go on")]);
    assert_eq!(now(&talk).await, pair("build", "build"));

    let chose = Entry::SkillChosen(SkillName("review".into()));
    assert_eq!(
        begin(&mut talk, "review", "review").await,
        [chose, user("go on")]
    );
    assert_eq!(begin(&mut talk, "review", "review").await, [user("go on")]);

    talk.add(opened("1", "refactor", "How to refactor.")).await;
    assert_eq!(now(&talk).await, pair("review", "refactor"));
    assert_eq!(begin(&mut talk, "review", "review").await.len(), 2);
    assert_eq!(now(&talk).await, pair("review", "review"));
}

#[tokio::test]
async fn the_model_is_reminded_of_a_skill_it_left_open() {
    let mut talk = talk().await;
    talk.add(opened("1", "refactor", "How to refactor.")).await;
    begin(&mut talk, "build", "refactor").await;
    let shown = texts(&talk.next().await);
    let [.., reminder, request] = &shown[..] else {
        panic!("{shown:?}");
    };
    assert!(
        reminder.contains("\"refactor\" is still open"),
        "{reminder}"
    );
    assert_eq!(request, "user: go on");
    assert_eq!(now(&talk).await, pair("build", "refactor"));
}

#[tokio::test]
async fn undoing_closes_what_the_model_opened_but_keeps_the_choice() {
    let mut talk = talk().await;
    begin(&mut talk, "review", "review").await;
    talk.add(opened("1", "refactor", "How to refactor.")).await;
    let undone = Undone {
        first: EntryNumber(1),
        why: Reason::new("it was stopped"),
        commands: Vec::new(),
        left: Vec::new(),
    };
    talk.add(Entry::Undone(undone)).await;
    assert_eq!(now(&talk).await, pair("review", "review"));
    let shown = texts(&talk.next().await);
    assert!(shown[0].contains("chose the skill \"review\""), "{shown:?}");
    assert!(!shown.join("\n").contains("How to refactor."), "{shown:?}");
}

#[tokio::test]
async fn a_summary_does_not_repeat_a_skill_the_user_has_left() {
    let mut talk = talk().await;
    talk.add(opened("1", "refactor", "How to refactor.")).await;
    let chose = Entry::SkillChosen(SkillName("review".into()));
    let notes = |entries: Vec<_>| work_notes(entries.iter()).skill;
    assert!(notes(talk.saved().await).is_some());
    talk.add(chose).await;
    assert_eq!(notes(talk.saved().await), None);
}

#[tokio::test]
async fn shortening_never_loses_the_instructions_of_the_open_skill() {
    let how = format!("How to refactor. {}", "Take care. ".repeat(300));
    let long = "word ".repeat(2_000);
    // Without a summary, long results are cut.
    for summariser in [fake_model::says("a summary"), fake_model::fails()] {
        let mut talk = Talk::new(6_000, summariser).await;
        talk.add_all([user("first"), opened("1", "refactor", &how)])
            .await;
        for number in 2..5 {
            talk.add(result(&number.to_string(), &long, vec![])).await;
        }
        let built = talk.next().await;
        assert!(built.compaction.is_some(), "it is shortened");
        let shown = texts(&built).join("\n");
        assert_eq!(shown.matches(how.trim()).count(), 1, "{shown}");
    }
}

#[tokio::test]
async fn shortening_never_cuts_the_step_of_a_workflow() {
    let step = format!("Step 2 of 2. {}", "Take care. ".repeat(300));
    let ended = Fact::WorkflowStepEnded(DoneStep {
        end: StepEnd::NotProven,
        values: BTreeMap::new(),
    });
    let mut talk = Talk::new(6_000, fake_model::fails()).await;
    talk.add_all([user("first"), result("1", &step, vec![ended])])
        .await;
    for number in 2..5 {
        let long = "word ".repeat(2_000);
        talk.add(result(&number.to_string(), &long, vec![])).await;
    }
    let shown = texts(&talk.next().await).join("\n");
    assert!(shown.contains(step.trim()), "{shown}");
}

#[tokio::test]
async fn undoing_also_takes_back_the_tools_of_a_skill() {
    let mut talk = talk().await;
    let case_file = ToolName("case_file".into());
    let fact = Fact::SkillOpened {
        skill: SkillName("investigation".into()),
        tools: vec![case_file.clone()],
    };
    talk.add(result("1", "How to investigate.", vec![fact]))
        .await;
    talk.add(opened("2", "build", "How to build.")).await;
    // One without tools leaves them as they are.
    let tools = talk.store_now().await.skills().tools;
    assert_eq!(tools, Some(vec![case_file]));
    let undone = Undone {
        first: EntryNumber(1),
        why: Reason::new("the user undid it"),
        commands: Vec::new(),
        left: Vec::new(),
    };
    talk.add(Entry::Undone(undone)).await;
    assert_eq!(talk.store_now().await.skills().tools, None);
}
