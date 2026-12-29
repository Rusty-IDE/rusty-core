//! The tool that opens another skill.

use std::time::Duration;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    protocol::{
        Access, Fact, RunScope, Skill, SkillName, Timeout, ToolName, ToolOutcome, ToolProblem,
        WayOfWorking,
    },
    skills::after,
    tools::{ToolAbout, ToolEnvironment, TypedTool},
};

/// How much of a description the model reads, in characters. All of them are in every request.
const LONGEST_DESCRIPTION: usize = 300;

/// Opens skills.
pub struct SwitchSkill {
    skills: Vec<Skill>,
    ways: Vec<WayOfWorking>,
    chosen: SkillName,
}

/// What to open.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchArguments {
    /// The name of the skill to open.
    skill: String,
    /// What you did and found out so far, and what comes next. The work goes on from this.
    summary: String,
}

impl SwitchSkill {
    /// Opens the skills of this environment.
    pub fn new(environment: &ToolEnvironment) -> Self {
        Self {
            skills: environment.skills.clone(),
            ways: environment.ways.clone(),
            chosen: environment.chosen_skill.clone(),
        }
    }

    fn ways(&self) -> String {
        let lines = self.ways.iter().map(ToString::to_string);
        lines.collect::<Vec<_>>().join("\n")
    }

    /// What to do when the work with this skill is done.
    fn next(&self, skill: &SkillName) -> String {
        let next = after(skill, &self.ways);
        if next.is_empty() {
            return format!("When this part is done, go back to \"{}\".", self.chosen.0);
        }
        format!(
            "When this part is done, go on in the way of working that fits the request:\n{next}\nWhen nothing more is to \
             open, finish the request."
        )
    }

    fn list(&self) -> String {
        let lines = self.skills.iter().map(|skill| {
            let about: String = skill
                .description
                .chars()
                .take(LONGEST_DESCRIPTION)
                .collect();
            format!("- {}: {about}", skill.name.0)
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

#[async_trait]
impl TypedTool for SwitchSkill {
    type Arguments = SwitchArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("switch_skill".into()),
            description: format!(
                "Opens a skill, which gives you the instructions for one kind of work. Only one is open at a time. The user \
                 chose \"{}\". Use this before you begin a part of the work that another skill is for. Never open the one \
                 that is open already.\nThe skills:\n{}\nThe ways of working, which say in which order they follow each \
                 other:\n{}",
                self.chosen.0,
                self.list(),
                self.ways()
            ),
            access: vec![Access::KeepNotes],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(10)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: SwitchArguments, _: &RunScope) -> ToolOutcome {
        let wanted = arguments.skill.trim();
        let Some(skill) = self.skills.iter().find(|skill| skill.name.0 == wanted) else {
            return bad_arguments(format!(
                "There is no skill \"{wanted}\". These exist:\n{}",
                self.list()
            ));
        };
        if arguments.summary.trim().is_empty() {
            return bad_arguments(
                "The summary is empty. Write what you know and what comes next.".into(),
            );
        }
        ToolOutcome::Done {
            text: format!(
                "The skill \"{}\" is open now. Its instructions follow, and those of other skills do not count any more.\n\n{}\n\n{}",
                skill.name.0,
                skill.text,
                self.next(&skill.name)
            ),
            facts: vec![Fact::SkillOpened {
                skill: skill.name.clone(),
                tools: skill.tools.clone(),
            }],
        }
    }
}

fn bad_arguments(text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text,
        facts: Vec::new(),
    }
}
