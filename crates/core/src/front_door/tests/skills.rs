//! Runs that change the skill.

use serde_json::json;

use super::support::{bench, request, Bench, Turn, CHAT};
use crate::{
    front_door::StartError,
    protocol::{
        CheckName, Entry, ModelInput, RunEvent, RunOutcome, RunPass, SkillName, ToolOutcome,
    },
    test_support::put,
};

fn switch(skill: &str) -> Turn {
    Turn::Call(
        "switch_skill",
        json!({ "skill": skill, "summary": "It is too long." }),
    )
}

fn pass(events: &[RunEvent]) -> &RunPass {
    let RunEvent::LetIn(pass) = &events[0] else {
        panic!("{:?}", events[0]);
    };
    pass
}

/// The name of the skill the user chose, and of the open one, when the run began.
fn skills(events: &[RunEvent]) -> (&str, &str) {
    let skills = pass(events).context.skills.as_ref().expect("it has tools");
    (&skills.chosen.name.0, &skills.open.0)
}

fn inputs(bench: &Bench) -> Vec<ModelInput> {
    bench
        .script
        .inputs
        .lock()
        .expect("no crash holds it")
        .clone()
}

fn add_skill(bench: &Bench, name: &str) {
    let folder = bench.folder.path().join(".rusty/skills").join(name);
    std::fs::create_dir_all(&folder).expect("it is writable");
    let text = format!("---\nname: {name}\ndescription: For {name}.\n---\nHow to {name}.");
    std::fs::write(folder.join("SKILL.md"), text).expect("it is writable");
}

#[tokio::test]
async fn the_model_opens_a_skill_which_stays_open_for_the_next_message() {
    let bench = bench(vec![
        switch("refactor"),
        Turn::Say("done"),
        switch("build"),
        Turn::Say("back"),
        Turn::Say("bye"),
    ]);
    let first = bench.run(request("split it")).await;
    assert_eq!(skills(&first), ("build", "build"));
    let second = bench.run(request("now a feature")).await;
    assert_eq!(skills(&second), ("build", "refactor"));
    let third = bench.run(request("thanks")).await;
    assert_eq!(skills(&third), ("build", "build"));

    let inputs = inputs(&bench);
    let told = format!("{:?}", inputs[1].history);
    assert!(
        told.contains("The skill \\\"refactor\\\" is open now"),
        "{told}"
    );
    // What came before stays the same, or the provider's cache would be lost.
    for (one, next) in inputs.iter().zip(&inputs[1..]) {
        assert_eq!(one.instructions, next.instructions);
        assert_eq!(one.tools, next.tools);
        assert_eq!(one.history[..], next.history[..one.history.len()]);
    }
}

#[tokio::test]
async fn a_skill_the_user_chooses_is_in_the_instructions_until_they_choose_another() {
    let bench = bench(vec![Turn::Say("ok"), Turn::Say("ok")]);
    add_skill(&bench, "proofread");
    let choice = request("look").skill(SkillName("proofread".into()));
    bench.run(choice).await;
    let events = bench.run(request("and now?")).await;
    assert_eq!(skills(&events), ("proofread", "proofread"));
    for input in inputs(&bench) {
        let last = input.instructions.last().expect("there are some");
        assert_eq!(last.text, "The skill \"proofread\":\nHow to proofread.");
    }
    let offered = inputs(&bench)[0].tools.clone();
    let tool = offered.iter().find(|tool| tool.name.0 == "switch_skill");
    let about = &tool.expect("it is offered").description;
    assert!(about.contains("chose \"proofread\"") && about.contains("- proofread: For proofread."));
}

#[tokio::test]
async fn a_wrong_switch_is_refused_and_changes_nothing() {
    let empty = Turn::Call(
        "switch_skill",
        json!({ "skill": "refactor", "summary": " " }),
    );
    let bench = bench(vec![
        switch("cook"),
        empty,
        Turn::Say("ok"),
        Turn::Say("ok"),
    ]);
    bench.run(request("go")).await;
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let answers = chat.entries.iter().filter_map(|saved| {
        let Entry::ToolResult { outcome, .. } = &saved.entry else {
            return None;
        };
        let ToolOutcome::Failed { text, .. } = outcome else {
            return None;
        };
        Some(text.as_str())
    });
    let answers: Vec<_> = answers.collect();
    assert!(answers[0].contains("no skill \"cook\"") && answers[0].contains("- refactor:"));
    assert!(answers[1].contains("summary is empty"));
    assert_eq!(
        skills(&bench.run(request("go on")).await),
        ("build", "build")
    );
}

#[tokio::test]
async fn a_deleted_skill_is_closed_or_has_to_be_replaced() {
    let bench = bench(vec![
        switch("proofread"),
        Turn::Say("ok"),
        Turn::Say("ok"),
        Turn::Say("ok"),
    ]);
    add_skill(&bench, "proofread");
    bench.run(request("go")).await;
    let folder = bench.folder.path().join(".rusty/skills");
    std::fs::remove_dir_all(&folder).expect("it is there");
    assert_eq!(
        skills(&bench.run(request("go on")).await),
        ("build", "build")
    );

    add_skill(&bench, "audit");
    bench
        .run(request("go").skill(SkillName("audit".into())))
        .await;
    std::fs::remove_dir_all(&folder).expect("it is there");
    let Err(StartError::Rejected(why)) = bench.start("go on").await else {
        panic!("it is refused");
    };
    assert_eq!(
        why.reasons[0].0,
        "The skill \"audit\" does not exist. Choose another one."
    );
}

#[tokio::test]
async fn a_chat_with_the_old_skill_for_specs_goes_on_with_the_one_that_builds() {
    let bench = bench(vec![Turn::Say("ok"), Turn::Say("ok")]);
    add_skill(&bench, "spec");
    bench
        .run(request("go").skill(SkillName("spec".into())))
        .await;
    let folder = bench.folder.path().join(".rusty/skills");
    std::fs::remove_dir_all(folder).expect("it is there");
    let next = bench.run(request("go on")).await;
    assert_eq!(skills(&next), ("spec-build", "spec-build"));
    let tools = &inputs(&bench)[1].tools;
    assert!(tools.iter().any(|tool| tool.name.0 == "finish_task"));
}

/// Whether the model had the case file, for each input.
fn had_case_file(bench: &Bench) -> Vec<bool> {
    let has = |input: &ModelInput| input.tools.iter().any(|tool| tool.name.0 == "case_file");
    inputs(bench).iter().map(has).collect()
}

fn open_case() -> Turn {
    let steps = json!([{ "kind": "open", "title": "It hangs", "question": "Why?" }]);
    Turn::Call("case_file", json!({ "steps": steps }))
}

#[tokio::test]
async fn a_tool_of_a_skill_comes_with_it_and_stays_until_the_user_chooses_another() {
    let bench = bench(vec![
        open_case(),
        switch("investigation"),
        switch("build"),
        Turn::Say("ok"),
        Turn::Say("ok"),
        Turn::Say("ok"),
    ]);
    bench.run(request("why?")).await;
    // Going back takes nothing away, or the provider would read the whole chat again. The next message agrees.
    bench.run(request("go on")).await;
    assert_eq!(had_case_file(&bench), [false, false, true, true, true]);
    let refused = format!("{:?}", inputs(&bench)[1].history);
    assert!(
        refused.contains("Open it with switch_skill first"),
        "{refused}"
    );

    bench
        .run(request("split it").skill(SkillName("refactor".into())))
        .await;
    assert_eq!(had_case_file(&bench).last(), Some(&false));
}

#[tokio::test]
async fn a_run_does_not_end_while_its_investigation_is_open() {
    let bench = bench(vec![
        open_case(),
        Turn::Say("It hangs because of the lock."),
        Turn::Say("ok"),
        Turn::Say("ok"),
        Turn::Say("ok"),
    ]);
    let choice = request("why?").skill(SkillName("investigation".into()));
    let events = bench
        .run(choice.finish_checks(vec![CheckName("cases_closed".into())]))
        .await;
    assert!(had_case_file(&bench).iter().all(|had| *had));
    let told = format!("{:?}", inputs(&bench)[2].history);
    assert!(told.contains("This investigation is still open"), "{told}");
    let Some(RunEvent::Finished(outcome)) = events.last() else {
        panic!("{events:?}");
    };
    let not_passed = vec![CheckName("cases_closed".into())];
    assert_eq!(*outcome, RunOutcome::Completed { not_passed });
}

#[tokio::test]
async fn the_model_reads_the_order_first_and_then_what_comes_next() {
    let bench = bench(vec![
        switch("design"),
        switch("guidelines"),
        Turn::Say("ok"),
    ]);
    let file = ".rusty/ways-of-working.md";
    put(
        bench.folder.path(),
        file,
        "- Feature: design, ask me, build\n",
    );
    bench.run(request("add it")).await;
    let inputs = inputs(&bench);
    let instructions = format!("{:?}", inputs[0].instructions);
    for part in [
        "decide which way of working fits",
        "write your plan with task_list",
    ] {
        assert!(instructions.contains(part), "{part}");
    }
    let mut tools = inputs[0].tools.iter();
    let tool = tools.find(|tool| tool.name.0 == "switch_skill");
    let about = &tool.expect("it is offered").description;
    assert!(
        about.contains("\n- Feature: design, then show the user"),
        "{about}"
    );
    let told = format!("{:?}", inputs[1].history);
    assert!(
        told.contains("- Feature: show the user the result"),
        "{told}"
    );
    // One that no way names leads back to the user's.
    let told = format!("{:?}", inputs[2].history.last());
    assert!(told.contains("go back to \\\"build\\\""), "{told}");
}

#[tokio::test]
async fn a_tool_of_two_skills_comes_with_either_and_names_both() {
    let check = || Turn::Call("check_workflow", json!({ "name": "plans/none" }));
    let turns = vec![check(), switch("long-build"), check(), Turn::Say("ok")];
    let bench = bench(turns);
    bench.run(request("plan it")).await;
    let history = format!("{:?}", inputs(&bench)[3].history);
    for part in [
        "workflow-author\\\" or \\\"long-build",
        ".rusty/plans/none.md: the file does not exist",
    ] {
        assert!(history.contains(part), "{part}: {history}");
    }
}
