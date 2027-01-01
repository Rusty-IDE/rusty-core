//! Names chosen by people. Each has its own type, so a tool name cannot be used as a skill name.

use serde::{Deserialize, Serialize};

/// A tool, such as `read_file`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ToolName(pub String);

/// A skill.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SkillName(pub String);

/// A workflow, by the name of its file. That of a plan begins with [`WorkflowName::PLANS`], so the two are never mixed up.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WorkflowName(pub String);

impl WorkflowName {
    /// What the name of a plan begins with.
    pub const PLANS: &str = "plans/";

    /// Whether it is the plan of work that is done once, and not work that is repeated.
    pub fn is_plan(&self) -> bool {
        self.0.starts_with(Self::PLANS)
    }
}

/// A model, as its integration names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModelName(pub String);

/// A model integration, such as `anthropic`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IntegrationName(pub String);

/// A stored credential. Only its name; never the secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CredentialName(pub String);

/// A context, such as `main` or `sub-agent`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContextName(pub String);

/// One part of the context, such as `changing-files`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartName(pub String);

/// A finish check.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CheckName(pub String);
