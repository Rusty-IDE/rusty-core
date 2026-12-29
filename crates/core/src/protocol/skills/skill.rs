//! Skills: instructions for one kind of work.

use serde::{Deserialize, Serialize};

use crate::protocol::{Origin, SkillName, ToolName};

/// Instructions for one kind of work. A skill never allows or forbids anything; the mode does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    /// Its name.
    pub name: SkillName,
    /// The kind of work it is for, in one or two sentences. The model decides from this alone.
    pub description: String,
    /// What the model reads when it is open.
    pub text: String,
    /// Tools that only this skill has. Only a built-in skill can name some, also when the project gave it another text.
    #[serde(default)]
    pub tools: Vec<ToolName>,
    /// Where it comes from.
    pub origin: Origin,
}

/// The skills of a run when it starts. The model can open another one with `switch_skill`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSkills {
    /// The one the user chose. The model goes back to it.
    pub chosen: Skill,
    /// The one that is open. It is another one when the model switched earlier in the chat.
    pub open: SkillName,
    /// The tools of skills that the model has at the start.
    #[serde(default)]
    pub tools: Vec<ToolName>,
}

impl SkillName {
    /// The skill of a chat in which nobody chose another one.
    pub fn usual() -> Self {
        Self("build".into())
    }
}
