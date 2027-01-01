//! What a request wants.
//!
//! # What it does
//! Gives every request the same form and fills in defaults. It decides nothing and starts nothing.
//!
//! # State it owns
//! None.
//!
//! # Why it is built this way
//! Every app sends the same thing, so the gatekeeper has one input to check, and a request can be shown and
//! saved.
//!
//! # What we rejected
//! Letting each app build a session through many calls. Nothing then holds the whole request.
//!
//! # Known weaknesses
//! It is wide, and every new feature will want to add a field.

use serde::{Deserialize, Serialize};

use crate::protocol::{
    CheckName, ContextDraft, ContextName, ConversationId, GoalChoice, Limits, McpServer, Mode,
    ModelChoice, ModelRef, ReplyFormat, RunId, SecretPolicy, SkillName, ToolName, UserMessage,
    WorkflowChoice,
};

/// Everything a request wants. Whether it may have it is the gatekeeper's decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    /// The chat.
    pub conversation: ConversationId,
    /// What the user wrote.
    pub message: UserMessage,
    /// The model, or the models to choose from.
    pub models: ModelChoice,
    /// The small model for summaries and helpers, if the user has set one.
    pub small_model: Option<ModelRef>,
    /// Which tools may ask it.
    pub smart_tools: SmartTools,
    /// Judges the milestones of a plan, and whether a goal is reached. `None`: the model that does the work.
    #[serde(default)]
    pub reviewer: Option<ModelRef>,
    /// The form of the final answer.
    pub answer: ReplyFormat,
    /// What to put into the context.
    pub context: ContextDraft,
    /// Set when the user chose another skill. `None`: the chat goes on with the one it has.
    pub skill: Option<SkillName>,
    /// Set when the user starts or gives up a workflow. `None`: the chat goes on with the one it has.
    pub workflow: Option<WorkflowChoice>,
    /// Set when the message is a goal, or when the user gives up the open one. `None`: the chat goes on with the one it has.
    pub goal: Option<GoalChoice>,
    /// The tools wanted.
    pub tools: WantedTools,
    /// The MCP servers wanted.
    pub mcp_servers: Vec<McpServer>,
    /// The finish checks wanted.
    pub finish_checks: Vec<CheckName>,
    /// How much the run may really do.
    pub mode: Mode,
    /// When to stop.
    pub limits: Limits,
    /// What to do with secrets in the model's input.
    pub secrets: SecretPolicy,
    /// The run that asks for this one, for a sub-agent.
    pub parent: Option<RunId>,
}

/// Which tools may ask the small model what matters. The others look for the words of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each tool can be chosen by itself"
)]
pub struct SmartTools {
    /// Reading long files.
    pub reading: bool,
    /// Searching the project.
    pub searching: bool,
    /// Reading long web pages.
    pub web: bool,
    /// Looking into the full output of commands.
    pub outputs: bool,
}

impl Default for SmartTools {
    fn default() -> Self {
        Self {
            reading: true,
            searching: true,
            web: true,
            outputs: true,
        }
    }
}

/// Which tools a request wants. There is no default, so no agent is without tools by accident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WantedTools {
    /// Every tool the mode allows.
    Usual,
    /// Every tool the mode allows, but not these.
    AllBut(Vec<ToolName>),
    /// Only these. One that does not exist or is not allowed rejects the request.
    Only(Vec<ToolName>),
    /// None, such as for a short text or a title.
    None,
}

/// Builds a [`Recipe`]. What is required goes into `new`; everything else has a default.
///
/// It cannot fail. Whether the request makes sense is the gatekeeper's question.
#[derive(Debug, Clone)]
pub struct RecipeBuilder {
    recipe: Recipe,
}

impl RecipeBuilder {
    /// A request with the `main` context, the skill of the chat, no MCP servers and no limits, answered in free text.
    pub fn new(
        conversation: ConversationId,
        message: UserMessage,
        models: ModelChoice,
        tools: WantedTools,
    ) -> Self {
        Self {
            recipe: Recipe {
                conversation,
                message,
                models,
                small_model: None,
                smart_tools: SmartTools::default(),
                reviewer: None,
                answer: ReplyFormat::default(),
                context: ContextDraft {
                    name: ContextName("main".into()),
                    parts: Vec::new(),
                },
                skill: None,
                workflow: None,
                goal: None,
                tools,
                mcp_servers: Vec::new(),
                finish_checks: Vec::new(),
                mode: Mode::default(),
                limits: Limits::default(),
                secrets: SecretPolicy::default(),
                parent: None,
            },
        }
    }

    /// Asks for the final answer in this form.
    pub fn answer(mut self, format: ReplyFormat) -> Self {
        self.recipe.answer = format;
        self
    }

    /// Uses this context.
    pub fn context(mut self, context: ContextDraft) -> Self {
        self.recipe.context = context;
        self
    }

    /// Goes on with this skill, because the user chose it.
    pub fn skill(mut self, skill: SkillName) -> Self {
        self.recipe.skill = Some(skill);
        self
    }

    /// Starts a workflow, or gives up the open one, because the user chose it.
    pub fn workflow(mut self, choice: WorkflowChoice) -> Self {
        self.recipe.workflow = Some(choice);
        self
    }

    /// Makes the message a goal, or gives up the open one.
    pub fn goal(mut self, choice: GoalChoice) -> Self {
        self.recipe.goal = Some(choice);
        self
    }

    /// Uses this small model for summaries and helpers.
    pub fn small_model(mut self, model: ModelRef) -> Self {
        self.recipe.small_model = Some(model);
        self
    }

    /// Has work judged by this model.
    pub fn reviewer(mut self, model: ModelRef) -> Self {
        self.recipe.reviewer = Some(model);
        self
    }

    /// Lets only these tools ask the small model.
    pub fn smart_tools(mut self, tools: SmartTools) -> Self {
        self.recipe.smart_tools = tools;
        self
    }

    /// Asks for these MCP servers.
    pub fn mcp_servers(mut self, servers: Vec<McpServer>) -> Self {
        self.recipe.mcp_servers = servers;
        self
    }

    /// Asks for these finish checks.
    pub fn finish_checks(mut self, checks: Vec<CheckName>) -> Self {
        self.recipe.finish_checks = checks;
        self
    }

    /// Sets how much the run may really do.
    pub fn mode(mut self, mode: Mode) -> Self {
        self.recipe.mode = mode;
        self
    }

    /// Sets when to stop.
    pub fn limits(mut self, limits: Limits) -> Self {
        self.recipe.limits = limits;
        self
    }

    /// Sets what to do with secrets.
    pub fn secrets(mut self, secrets: SecretPolicy) -> Self {
        self.recipe.secrets = secrets;
        self
    }

    /// Makes this the request of a sub-agent of `run`.
    pub fn parent(mut self, run: RunId) -> Self {
        self.recipe.parent = Some(run);
        self
    }

    /// The finished request.
    pub fn build(self) -> Recipe {
        self.recipe
    }
}
