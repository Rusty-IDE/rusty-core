//! The real [`ToolRunner`]: the tools of one run, with the rules of the pass.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    refusals::{bad_arguments, not_allowed, readable, skill_not_open, unknown_tool},
    time_limit::run_in_time,
};
use crate::protocol::{
    Access, CallDecision, CallOrder, Reason, Refusal, Ruling, RunScope, Skill, SkillName, Tool,
    ToolCall, ToolCallRequest, ToolName, ToolOutcome, ToolProblem, ToolRule, ToolRunner, ToolSpec,
};

/// The tools of one run and what the pass says about each. Remembers nothing between calls.
pub struct Toolbox {
    tools: Vec<(Arc<dyn Tool>, Ruling)>,
    /// The tools that belong to a skill, and to which.
    of_skills: Vec<(ToolName, SkillName)>,
}

impl Toolbox {
    /// Puts each tool together with its rule. A tool without a rule is refused.
    ///
    /// Fails when two tools share a name, old names included.
    pub fn new(tools: Vec<Arc<dyn Tool>>, rules: &[ToolRule]) -> Result<Self, ToolboxError> {
        if let Some(name) = name_used_twice(&tools) {
            return Err(ToolboxError::NameUsedTwice(name));
        }
        let with_rule = |tool: Arc<dyn Tool>| {
            let ruling = ruling_for(tool.spec(), rules);
            (tool, ruling)
        };
        let tools: Vec<_> = tools.into_iter().map(with_rule).collect();
        Ok(Self {
            tools,
            of_skills: Vec::new(),
        })
    }

    /// Keeps the tools of these skills back until the model has them.
    #[must_use]
    pub fn with_skills(mut self, skills: &[Skill]) -> Self {
        let of_skill = |skill: &Skill| {
            let named = |tool: &ToolName| (tool.clone(), skill.name.clone());
            skill.tools.iter().map(named).collect::<Vec<_>>()
        };
        self.of_skills = skills.iter().flat_map(of_skill).collect();
        self
    }

    /// The skills of which one must be open for this tool. None when the model has it already, or when it belongs to no skill.
    fn missing_skills(&self, tool: &ToolName, open: &[ToolName]) -> Vec<&SkillName> {
        if open.contains(tool) {
            return Vec::new();
        }
        let of_tool = self.of_skills.iter().filter(|(name, _)| name == tool);
        of_tool.map(|(_, skill)| skill).collect()
    }

    /// The call, ready to run, or why it is refused.
    fn check(&self, request: &ToolCallRequest, open: &[ToolName]) -> Result<ToolCall, Refusal> {
        let Some((tool, ruling)) = self.find(&request.name) else {
            return Err(unknown_tool(&request.name, &self.specs(open)));
        };
        let spec = tool.spec();
        if let Ruling::Refused(why) = ruling {
            return Err(not_allowed(&spec.name, why));
        }
        let missing = self.missing_skills(&spec.name, open);
        if !missing.is_empty() {
            return Err(skill_not_open(&spec.name, &missing));
        }
        let arguments = readable(spec, &request.arguments)?;
        tool.check(arguments)
            .map_err(|problem| bad_arguments(spec, &problem))?;
        Ok(ToolCall {
            call: request.call.clone(),
            tool: spec.name.clone(),
            arguments: arguments.clone(),
        })
    }

    /// The tool with this name, now or before, and its rule.
    fn find(&self, name: &str) -> Option<(&dyn Tool, &Ruling)> {
        let wanted = ToolName(name.into());
        let mut tools = self.tools.iter();
        let found = tools.find(|(tool, _)| tool.spec().is_called(&wanted));
        found.map(|(tool, ruling)| (tool.as_ref(), ruling))
    }
}

#[async_trait]
impl ToolRunner for Toolbox {
    fn specs(&self, open: &[ToolName]) -> Vec<ToolSpec> {
        let allowed = self
            .tools
            .iter()
            .filter(|(_, ruling)| matches!(ruling, Ruling::Allowed { .. }));
        let specs = allowed.map(|(tool, _)| tool.spec());
        let offered = specs.filter(|spec| self.missing_skills(&spec.name, open).is_empty());
        offered.cloned().collect()
    }

    fn decide(&self, request: &ToolCallRequest, open: &[ToolName]) -> CallDecision {
        self.check(request, open)
            .map_or_else(CallDecision::Refuse, CallDecision::Run)
    }

    fn order(&self, call: &ToolCall) -> CallOrder {
        let changes_nothing = |spec: &ToolSpec| {
            let harmless = [[Access::ReadFiles], [Access::StartAgents]];
            harmless.iter().any(|access| spec.access == access) && spec.extra_access.is_empty()
        };
        match self.find(&call.tool.0) {
            Some((tool, _)) if changes_nothing(tool.spec()) => CallOrder::Together,
            Some(_) | None => CallOrder::Alone,
        }
    }

    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome {
        let Some((tool, Ruling::Allowed { without })) = self.find(&call.tool.0) else {
            return ToolOutcome::Failed {
                problem: ToolProblem::Refused,
                text: format!("This run cannot use the tool \"{}\".", call.tool.0),
                facts: Vec::new(),
            };
        };
        let scope = scope.for_call(call.call.clone(), without.clone());
        let work = tool.run(call, &scope);
        run_in_time(work, tool.spec().timeout, &scope).await
    }
}

/// What the pass says about a tool. One that does not say that it starts commands never can, whatever the pass says.
fn ruling_for(tool: &ToolSpec, rules: &[ToolRule]) -> Ruling {
    let rule = rules.iter().find(|rule| rule.tool == tool.name);
    let Some(rule) = rule else {
        return Ruling::Refused(Reason::new("the run has no rule for it"));
    };
    let mut ruling = rule.ruling.clone();
    if let Ruling::Allowed { without } = &mut ruling {
        let commands = Access::RunCommands;
        let declared = tool.access.contains(&commands) || tool.extra_access.contains(&commands);
        if !declared && !without.contains(&commands) {
            without.push(commands);
        }
    }
    ruling
}

fn name_used_twice(tools: &[Arc<dyn Tool>]) -> Option<ToolName> {
    let names: Vec<_> = tools
        .iter()
        .flat_map(|tool| std::iter::once(&tool.spec().name).chain(&tool.spec().old_names))
        .collect();
    let repeated = |(place, name): &(usize, &&ToolName)| names[..*place].contains(name);
    names
        .iter()
        .enumerate()
        .find(repeated)
        .map(|(_, name)| (*name).clone())
}

/// The tools do not fit together.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToolboxError {
    /// Two tools use one name.
    #[error("two tools use the name {:?}", .0.0)]
    NameUsedTwice(ToolName),
}
