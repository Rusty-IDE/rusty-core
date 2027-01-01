//! Requests and tools for the tests.

use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::{
    gate::{let_in, Available, AvailableModel, ParentRun},
    protocol::{
        Abilities, Access, AutoChoice, ConversationId, CredentialName, FoundModel, IntegrationName,
        Limits, McpConnection, McpServer, ModelChoice, ModelInfo, ModelName, ModelRef, Origin,
        Ruling, RunId, RunPass, RunSkills, Skill, SkillName, Timeout, Tokens, ToolName, ToolSpec,
        UserMessage,
    },
    recipe::{RecipeBuilder, WantedTools},
};

pub const RUN: RunId = RunId(Uuid::from_u128(1));
pub const PARENT: RunId = RunId(Uuid::from_u128(2));

pub fn request(tools: WantedTools) -> RecipeBuilder {
    let message = UserMessage { parts: Vec::new() };
    let chat = ConversationId(Uuid::from_u128(3));
    RecipeBuilder::new(chat, message, ModelChoice::One(model("big")), tools)
}

pub fn only(names: &[&str]) -> WantedTools {
    WantedTools::Only(names.iter().map(|name| ToolName((*name).into())).collect())
}

pub fn model(name: &str) -> ModelRef {
    ModelRef {
        integration: IntegrationName("provider".into()),
        model: ModelName(name.into()),
        credential: CredentialName("key".into()),
        effort: None,
    }
}

/// A model that works and can do everything it should.
pub fn known_model(name: &str) -> AvailableModel {
    let can = Abilities {
        use_tools: true,
        use_several_tools: true,
        see_pictures: true,
        think: true,
        answer_in_json: true,
        run_own_tools: false,
    };
    AvailableModel {
        model: model(name),
        found: FoundModel::Listed(ModelInfo {
            name: ModelName(name.into()),
            label: name.into(),
            context_window: Tokens(100_000),
            max_output: Tokens(8_000),
            can,
            efforts: Vec::new(),
            route: None,
        }),
        signed_in: true,
        cost_known: true,
    }
}

pub fn change_info(known: &mut AvailableModel, change: impl FnOnce(&mut ModelInfo)) {
    let (FoundModel::Listed(info) | FoundModel::Assumed(info)) = &mut known.found;
    change(info);
}

pub fn tool(name: &str, access: &[Access]) -> ToolSpec {
    ToolSpec {
        name: ToolName(name.into()),
        description: String::new(),
        arguments: json!({}),
        access: access.to_vec(),
        extra_access: Vec::new(),
        timeout: Timeout::None,
        old_names: Vec::new(),
    }
}

/// The model "big" and one tool for each kind of access that matters.
pub fn everything() -> Available {
    let mut apply_changes = tool("apply_changes", &[Access::WriteFiles]);
    apply_changes.extra_access = vec![Access::RunCommands];
    Available {
        models: vec![known_model("big")],
        auto: AutoChoice::NotSetUp,
        tools: vec![
            tool("read_file", &[Access::ReadFiles]),
            tool("repo_overview", &[Access::ReadFiles]),
            tool("web_search", &[Access::Network]),
            tool("ask_user", &[Access::AskUser]),
            apply_changes,
            tool("run_command", &[Access::RunCommands]),
            tool("save_plan", &[Access::SavePlan]),
            tool("start_agent", &[Access::StartAgents]),
            tool("task_list", &[Access::KeepNotes]),
        ],
        skills: Ok(skills()),
        workflow: Ok(None),
        goal: None,
        finish_checks: Vec::new(),
        missing: Vec::new(),
        parent: None,
    }
}

pub fn skills() -> RunSkills {
    let chosen = Skill {
        name: SkillName("review".into()),
        description: String::new(),
        text: String::new(),
        tools: Vec::new(),
        origin: Origin::User,
    };
    RunSkills {
        tools: Vec::new(),
        open: chosen.name.clone(),
        chosen,
    }
}

pub fn mcp_server(name: &str) -> McpServer {
    let connection = McpConnection::Address { url: String::new() };
    McpServer {
        name: name.into(),
        connection,
        credentials: Vec::new(),
        answers_within: Duration::from_secs(30),
    }
}

/// What exists for a sub-agent of a run that was let in with this request.
pub fn started_by(parent: RecipeBuilder, left: Limits) -> Available {
    let pass = let_in(PARENT, parent.build(), &everything()).expect("the parent is let in");
    Available {
        parent: Some(ParentRun { pass, left }),
        ..everything()
    }
}

pub fn allowed(pass: &RunPass) -> Vec<&str> {
    let rules = pass
        .tools
        .iter()
        .filter(|rule| matches!(rule.ruling, Ruling::Allowed { .. }));
    rules.map(|rule| rule.tool.0.as_str()).collect()
}

/// The access a tool has to do without, or `None` when it is refused.
pub fn without<'a>(pass: &'a RunPass, name: &str) -> Option<&'a [Access]> {
    let rule = pass.tools.iter().find(|rule| rule.tool.0 == name)?;
    match &rule.ruling {
        Ruling::Allowed { without } => Some(without),
        Ruling::Refused(_) => None,
    }
}
