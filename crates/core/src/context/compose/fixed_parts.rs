//! Everything in an input except the history.

use super::size::{size_of_text, size_of_tool};
use crate::{
    context::parts::{Chosen, PartError, Texts},
    protocol::{
        ContextSelection, Mode, Origin, PartName, PartOutcome, PartReport, Section, Tokens,
        ToolSpec,
    },
};

/// The parts around the history, and the report on them.
pub(in crate::context) struct FixedParts {
    /// The base prompt and the skill.
    pub instructions: Vec<Section>,
    /// What the app added. It can be different in the next run, so it is not part of the instructions.
    pub changing: Vec<Section>,
    pub before_history: Vec<PartReport>,
    pub after_history: Vec<PartReport>,
}

impl FixedParts {
    pub fn new(
        texts: &Texts,
        selection: &ContextSelection,
        mode: Mode,
        tools: &[ToolSpec],
    ) -> Result<Self, PartError> {
        let mut instructions = Vec::new();
        let mut before_history = Vec::new();
        for Chosen { part, left_out } in texts.context(&selection.name, mode, tools)? {
            let section = Section {
                name: part.name.clone(),
                text: part.text.clone(),
            };
            let mut report = included(&section, part.origin);
            match left_out {
                Some(why) => report.outcome = PartOutcome::LeftOut(why),
                None => instructions.push(section),
            }
            before_history.push(report);
        }
        if let Some(skill) = selection.skills.as_ref().map(|skills| &skills.chosen) {
            let section = Section {
                name: PartName("skill".into()),
                text: format!("The skill \"{}\":\n{}", skill.name.0, skill.text),
            };
            before_history.push(included(&section, skill.origin));
            instructions.push(section);
        }
        before_history.push(PartReport {
            name: PartName("tools".into()),
            origin: Origin::Run,
            size: Tokens(tools.iter().map(|tool| size_of_tool(tool).0).sum()),
            outcome: PartOutcome::Included,
        });
        let changing = &selection.parts;
        let after_history = changing.iter().map(|part| included(part, Origin::Run));
        Ok(Self {
            instructions,
            changing: changing.clone(),
            before_history,
            after_history: after_history.collect(),
        })
    }

    /// The size of all of them.
    pub fn size(&self) -> Tokens {
        let parts = self.before_history.iter().chain(&self.after_history);
        let seen = parts.filter(|part| part.outcome == PartOutcome::Included);
        Tokens(seen.map(|part| part.size.0).sum())
    }
}

fn included(section: &Section, origin: Origin) -> PartReport {
    PartReport {
        name: section.name.clone(),
        origin,
        size: size_of_text(&section.text),
        outcome: PartOutcome::Included,
    }
}
