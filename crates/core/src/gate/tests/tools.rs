//! What a run may use.

use super::requests::{allowed, everything, only, request, tool, without, RUN};
use crate::{
    gate::{let_in, Available},
    protocol::{
        Access::RunCommands, ContextDraft, ContextName, DraftPart, Mode, PartName, RunPass,
        Section, ToolName,
    },
    recipe::{RecipeBuilder, WantedTools},
};

const READERS: [&str; 4] = ["read_file", "repo_overview", "web_search", "ask_user"];

fn pass(request: RecipeBuilder, available: &Available) -> RunPass {
    let_in(RUN, request.build(), available).expect("the request is let in")
}

#[test]
fn the_mode_decides_which_tools_and_commands_are_allowed() {
    let table: [(Mode, &[&str]); 3] = [
        (
            Mode::Execute,
            &["apply_changes", "run_command", "start_agent"],
        ),
        (Mode::Plan, &["save_plan", "start_agent"]),
        (Mode::Virtual, &["apply_changes", "start_agent"]),
    ];
    for (mode, more) in table {
        let pass = pass(request(WantedTools::Usual).mode(mode), &everything());
        let expected = [&READERS, more, &["task_list"]].concat();
        assert_eq!(allowed(&pass), expected, "{mode:?}");
    }
}

#[test]
fn a_tool_that_names_no_access_is_refused() {
    let available = Available {
        tools: vec![tool("unclear", &[])],
        ..everything()
    };
    assert!(allowed(&pass(request(WantedTools::Usual), &available)).is_empty());
}

#[test]
fn a_tool_works_without_the_extra_access_it_may_not_have() {
    let usual = || request(WantedTools::Usual);
    let table = [
        ("execute mode", usual(), everything(), vec![]),
        (
            "virtual mode",
            usual().mode(Mode::Virtual),
            everything(),
            vec![RunCommands],
        ),
    ];
    for (case, request, available, expected) in table {
        let pass = pass(request, &available);
        assert_eq!(
            without(&pass, "apply_changes"),
            Some(expected.as_slice()),
            "{case}"
        );
    }
}

#[test]
fn a_tool_can_be_asked_for_by_its_old_name() {
    let mut available = everything();
    available.tools[0].old_names = vec![ToolName("fs.read".into())];
    assert_eq!(
        allowed(&pass(request(only(&["fs.read"])), &available)),
        ["read_file"]
    );
}

#[test]
fn a_request_without_tools_gets_no_tools_and_no_skills() {
    let pass = pass(request(WantedTools::None), &everything());
    assert!(allowed(&pass).is_empty());
    assert_eq!(pass.context.skills, None);
}

#[test]
fn context_about_a_refused_tool_is_left_out() {
    let part = |name: &str, needs: Option<&str>| DraftPart {
        section: Section {
            name: PartName(name.into()),
            text: String::new(),
        },
        needs: needs.map(|tool| ToolName(tool.into())),
    };
    let parts = vec![
        part("open file", None),
        part("how to read", Some("read_file")),
        part("how to run", Some("run_command")),
    ];
    let draft = ContextDraft {
        name: ContextName("main".into()),
        parts,
    };
    let pass = pass(
        request(WantedTools::Usual).mode(Mode::Plan).context(draft),
        &everything(),
    );
    let kept: Vec<_> = pass
        .context
        .parts
        .iter()
        .map(|part| part.name.0.as_str())
        .collect();
    assert_eq!(kept, ["open file", "how to read"]);
}

#[test]
fn a_request_can_leave_out_single_tools() {
    let but = WantedTools::AllBut(vec![ToolName("read_file".into())]);
    let without_it = pass(request(but), &everything());
    let all = pass(request(WantedTools::Usual), &everything());
    let mut expected = allowed(&all);
    expected.retain(|name| *name != "read_file");
    assert_eq!(allowed(&without_it), expected);
    assert!(expected.len() < allowed(&all).len());
}
