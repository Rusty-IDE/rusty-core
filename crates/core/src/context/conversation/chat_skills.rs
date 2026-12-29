//! Which skill is open in a chat.

use super::{is_undone, StoredConversation};
use crate::protocol::{Entry, Fact, Note, Reason, RunSkills, SkillName, ToolName, ToolOutcome};

/// The skills of a chat, as its entries tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSkills {
    /// The one the user chose last.
    pub chosen: SkillName,
    /// The one that is open.
    pub open: SkillName,
    /// The tools of the last skill the model opened that has some. `None` when it has those of the chosen skill.
    pub tools: Option<Vec<ToolName>>,
}

impl StoredConversation {
    /// The skills of this chat now. What the user chose stays when they undo a run. What the model opened does not.
    pub fn skills(&self) -> ChatSkills {
        let mut skills = both(&SkillName::usual());
        for saved in &self.entries {
            if let Entry::SkillChosen(name) = &saved.entry {
                skills = both(name);
            } else if let Some((name, tools)) = opened(&saved.entry) {
                if !is_undone(&self.entries, saved.number) {
                    skills.open = name.clone();
                    if !tools.is_empty() {
                        skills.tools = Some(tools.to_vec());
                    }
                }
            }
        }
        skills
    }

    /// What to add before the next message of the user, when a run starts with these skills: that the user chose another
    /// one, or a reminder that the model did not go back yet.
    pub fn about_skills(&self, now: &RunSkills) -> Option<Entry> {
        let (chosen, open) = (&now.chosen.name, &now.open);
        if chosen != open {
            return Some(Entry::Advice(Note {
                name: "open-skill".into(),
                text: format!(
                    "The skill \"{}\" is still open. When the next message asks for other work, use switch_skill first.",
                    open.0
                ),
                reason: Reason::new("the model did not go back yet"),
            }));
        }
        let before = self.skills();
        let changed = (&before.chosen, &before.open) != (chosen, open);
        changed.then(|| Entry::SkillChosen(chosen.clone()))
    }
}

fn both(name: &SkillName) -> ChatSkills {
    ChatSkills {
        chosen: name.clone(),
        open: name.clone(),
        tools: None,
    }
}

/// The skill the model opened here, and its tools.
fn opened(entry: &Entry) -> Option<(&SkillName, &[ToolName])> {
    let Entry::ToolResult { outcome, .. } = entry else {
        return None;
    };
    skill_opened_by(outcome)
}

/// The skill this call opened, and its tools.
pub(in crate::context) fn skill_opened_by(
    outcome: &ToolOutcome,
) -> Option<(&SkillName, &[ToolName])> {
    let mut opened = outcome.facts().iter().filter_map(|fact| {
        let Fact::SkillOpened { skill, tools } = fact else {
            return None;
        };
        Some((skill, tools.as_slice()))
    });
    opened.next()
}
