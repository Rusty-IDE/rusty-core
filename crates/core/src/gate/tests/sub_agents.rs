//! What a sub-agent may do.

use super::requests::{allowed, mcp_server, only, request, started_by, without, PARENT, RUN};
use crate::{
    gate::{let_in, Available},
    protocol::{Access, Limits, McpTools, Mode, RunPass, SecretPolicy},
    recipe::{RecipeBuilder, WantedTools},
};

fn normal_parent() -> Available {
    started_by(request(WantedTools::Usual), Limits::default())
}

fn sub_agent(request: RecipeBuilder, available: &Available) -> RunPass {
    let_in(RUN, request.parent(PARENT).build(), available).expect("the sub-agent is let in")
}

#[test]
fn it_only_reads_unless_it_asks_for_more() {
    let usual = sub_agent(request(WantedTools::Usual), &normal_parent());
    assert_eq!(
        allowed(&usual),
        ["read_file", "repo_overview", "web_search"]
    );

    let editor = sub_agent(request(only(&["apply_changes"])), &normal_parent());
    assert_eq!(allowed(&editor), ["apply_changes"]);
    assert_eq!(without(&editor, "apply_changes"), Some([].as_slice()));
}

#[test]
fn it_never_gets_a_tool_its_parent_lacks() {
    let parent = started_by(request(only(&["read_file"])), Limits::default());
    assert_eq!(
        allowed(&sub_agent(request(WantedTools::Usual), &parent)),
        ["read_file"]
    );

    let asks_for_more = request(only(&["run_command"])).parent(PARENT).build();
    let rejection = let_in(RUN, asks_for_more, &parent).expect_err("it is refused");
    let expected =
        "The tool \"run_command\" cannot be used: the run that started this one may not use it.";
    assert_eq!(rejection.reasons[0].0, expected);
}

#[test]
fn its_tools_lack_the_extra_access_they_lack_in_the_parent() {
    let mut available = normal_parent();
    let parent = available.parent.as_mut().expect("there is a parent");
    for rule in &mut parent.pass.tools {
        if rule.tool.0 == "apply_changes" {
            let without = vec![Access::RunCommands];
            rule.ruling = crate::protocol::Ruling::Allowed { without };
        }
    }
    let pass = sub_agent(request(only(&["apply_changes"])), &available);
    assert_eq!(
        without(&pass, "apply_changes"),
        Some([Access::RunCommands].as_slice())
    );
}

#[test]
fn it_cannot_start_agents() {
    let asks = request(only(&["start_agent"])).parent(PARENT).build();
    let rejection = let_in(RUN, asks, &normal_parent()).expect_err("it is refused");
    let expected = "The tool \"start_agent\" cannot be used: a sub-agent cannot start agents.";
    assert_eq!(rejection.reasons[0].0, expected);
}

#[test]
fn it_takes_over_mode_secrets_and_what_is_left_of_the_limits() {
    let left = Limits {
        turns: Some(4),
        ..Limits::default()
    };
    let parent = request(WantedTools::Usual)
        .mode(Mode::Virtual)
        .secrets(SecretPolicy::Block);
    let available = started_by(parent, left.clone());
    let greedy = request(WantedTools::Usual)
        .mode(Mode::Execute)
        .secrets(SecretPolicy::Off);
    let pass = sub_agent(greedy, &available);
    assert_eq!(
        (pass.mode, pass.secrets, pass.limits),
        (Mode::Virtual, SecretPolicy::Block, left)
    );
}

#[test]
fn it_gets_no_mcp_servers() {
    let asks = request(WantedTools::Usual).mcp_servers(vec![mcp_server("jira")]);
    let pass = sub_agent(asks, &normal_parent());
    assert!(matches!(pass.mcp_servers[0].tools, McpTools::Refused(_)));
}

#[test]
fn it_opens_no_skill() {
    assert!(normal_parent().skills.is_ok());
    let pass = sub_agent(request(WantedTools::Usual), &normal_parent());
    assert_eq!(pass.context.skills, None);
}
