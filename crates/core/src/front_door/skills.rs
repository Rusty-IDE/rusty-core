//! The skills of a run.

use super::parts::CoreParts;
use crate::{
    context::conversation::StoredConversation,
    protocol::{Reason, RunSkills, Skill, SkillName},
    recipe::Recipe,
    skills::{find_skills, FoundSkills},
};

impl CoreParts {
    /// The skills of the project, as they are now.
    pub async fn skills(&self) -> FoundSkills {
        let project = self.workspace.folder().to_owned();
        let found = tokio::task::spawn_blocking(move || find_skills(&project));
        found.await.unwrap_or_default()
    }
}

/// What a skill is called now that older chats know by another name. `spec` did all steps of a change, and building took the longest.
fn new_name(name: &str) -> Option<&'static str> {
    (name == "spec").then_some("spec-build")
}

/// The one the request names is chosen and open. Otherwise the chat goes on with its own. When the open one was deleted, the
/// chosen one is open again.
pub(super) fn skills_of(
    recipe: &Recipe,
    chat: &StoredConversation,
    all: &[Skill],
) -> Result<RunSkills, Reason> {
    let before = chat.skills();
    let (chosen, open, tools) = match &recipe.skill {
        Some(name) => (name, name, None),
        None => (&before.chosen, &before.open, before.tools),
    };
    let named = |name: &str| all.iter().find(|skill| skill.name.0 == name);
    // One with a new name has tools that the chat could not know.
    let tools = tools.filter(|_| named(&chosen.0).is_some());
    let find = |name: &SkillName| named(&name.0).or_else(|| named(new_name(&name.0)?));
    let Some(chosen) = find(chosen) else {
        let name = &chosen.0;
        return Err(Reason(format!(
            "The skill \"{name}\" does not exist. Choose another one."
        )));
    };
    Ok(RunSkills {
        open: find(open).unwrap_or(chosen).name.clone(),
        tools: tools.unwrap_or_else(|| chosen.tools.clone()),
        chosen: chosen.clone(),
    })
}
