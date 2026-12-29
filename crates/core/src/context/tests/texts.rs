//! The texts and the user's edits.

use serde_json::json;

use crate::{
    context::parts::{Fingerprint, PartError, PersonalEdit, Texts},
    protocol::{
        Access, ContextName, Mode, Origin, PartName, Timeout, ToolName, ToolSpec, START_AGENT,
    },
};

fn context(texts: &Texts, name: &str, mode: Mode) -> Vec<String> {
    let chosen = texts
        .context(&ContextName(name.into()), mode, &[])
        .expect("it is there");
    let sent = chosen.iter().filter(|chosen| chosen.left_out.is_none());
    sent.map(|chosen| chosen.part.name.0.clone()).collect()
}

fn problem(xml: &str) -> String {
    match Texts::from_xml(xml, Vec::new()) {
        Err(PartError::Broken(problem)) => problem,
        other => panic!("it must be refused: {other:?}"),
    }
}

#[test]
fn our_own_texts_are_right() {
    let texts = Texts::new(Vec::new()).expect("they can be read");
    assert_eq!(
        context(&texts, "main", Mode::Execute),
        ["role", "working", "outside-text", "answering"]
    );
    assert_eq!(
        context(&texts, "sub-agent", Mode::Execute),
        ["role", "sub-agent", "working", "outside-text"]
    );
    let all: usize = texts.parts().map(|part| part.text.len()).sum();
    assert!(
        all < 6_000,
        "the prompt is read with every message, so keep it short: {all}"
    );
    assert!(texts.parts().all(|part| part.origin == Origin::BuiltIn));
}

/// Whether an agent with this tool is told about it.
fn is_told(context: &str, tool: &str, part: &str) -> bool {
    let texts = Texts::new(Vec::new()).expect("they can be read");
    let tool = ToolSpec {
        name: ToolName(tool.into()),
        description: String::new(),
        arguments: json!({}),
        access: vec![Access::ReadFiles],
        extra_access: Vec::new(),
        timeout: Timeout::None,
        old_names: Vec::new(),
    };
    let chosen = texts.context(&ContextName(context.into()), Mode::Execute, &[tool]);
    let chosen = chosen.expect("it is there");
    let mut sent = chosen.iter().filter(|chosen| chosen.left_out.is_none());
    sent.any(|chosen| chosen.part.name.0 == part)
}

#[test]
fn only_an_agent_that_can_start_helpers_is_told_about_them() {
    assert!(is_told("main", START_AGENT, "helpers"));
    assert!(!is_told("sub-agent", START_AGENT, "helpers"));
}

#[test]
fn every_agent_that_can_ask_about_the_project_is_told_when() {
    for context in ["main", "sub-agent"] {
        assert!(is_told(context, "repo_context", "project"));
        assert!(!is_told(context, "read_file", "project"));
    }
}

#[test]
fn the_model_is_told_last_that_it_may_not_do_everything() {
    let texts = Texts::new(Vec::new()).expect("they can be read");
    for name in ["main", "sub-agent"] {
        let everything = context(&texts, name, Mode::Execute);
        for (mode, part) in [(Mode::Plan, "plan-mode"), (Mode::Virtual, "virtual-mode")] {
            let mut expected = everything.clone();
            expected.push(part.into());
            assert_eq!(context(&texts, name, mode), expected);
        }
    }
}

#[test]
fn indentation_of_the_file_is_not_a_part_of_the_text() {
    let xml = "<t><part name=\"a\">\n    One:\n      - two\n\n    three\n  </part></t>";
    let texts = Texts::from_xml(xml, Vec::new()).expect("it is right");
    let part = texts.parts().next().expect("there is one");
    assert_eq!(part.text, "One:\n  - two\n\nthree");
}

#[test]
fn mistakes_in_the_file_are_refused() {
    assert!(problem("<t><prat name=\"a\">x</prat></t>").contains("<prat> is not known"));
    assert!(problem("<t><part>x</part></t>").contains("no \"name\""));
    assert!(problem("<t><part name=\"a\"> </part></t>").contains("must hold text"));
    assert!(problem("<t><part name=\"a\">x<b/></part></t>").contains("nothing else"));
    let twice = "<t><part name=\"a\">x</part><part name=\"a\">y</part></t>";
    assert!(problem(twice).contains("there twice"));
    let include = |text: &str| {
        problem(&format!(
            "<t><part name=\"a\">x</part><context name=\"c\">{text}</context></t>"
        ))
    };
    assert!(include("<include part=\"b\"/>").contains("no part \"b\""));
    assert!(include("<include part=\"a\" need=\"x\"/>").contains("no \"need\""));
    assert!(include("<include part=\"a\" mode=\"x\"/>").contains("no mode \"x\""));
    assert!(include("<part name=\"a\"/>").contains("only <include>"));
}

#[test]
fn a_personal_edit_replaces_our_text() {
    let ours = Texts::new(Vec::new()).expect("they can be read");
    let role = ours
        .parts()
        .find(|part| part.name.0 == "role")
        .expect("it is there");
    let edit = |part: &str, replaces: &str| PersonalEdit {
        part: PartName(part.into()),
        text: "Mine.".into(),
        replaces: Fingerprint::of(replaces),
    };
    let texts = Texts::new(vec![
        edit("role", &role.text),
        edit("working", "older"),
        edit("gone", "x"),
    ]);
    let texts = texts.expect("they can be read");
    let outdated: Vec<_> = texts
        .outdated()
        .iter()
        .map(|edit| edit.part.0.as_str())
        .collect();
    assert_eq!(outdated, ["working", "gone"]);
    let mine = texts
        .parts()
        .filter(|part| part.text == "Mine." && part.origin == Origin::User);
    assert_eq!(mine.count(), 2);
}
