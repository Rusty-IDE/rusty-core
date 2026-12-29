//! In which order skills follow each other, for each kind of request.

use std::fmt;

use crate::protocol::{Skill, SkillName, Step, WayOfWorking};

/// Where a project says it, from its folder.
pub const WAYS_FILE: &str = ".rusty/ways-of-working.md";

/// What counts in a project that says nothing.
pub const USUAL_WAYS: &str = include_str!("built_in/ways-of-working.md");

const ASK: &str = "ask me";
const NO_SKILL: &str = "no skill";
const IF_NEEDED: &str = " if needed";

/// The ways in this text, and what is wrong with the others. Each line that begins with `- ` is one, such as
/// `- New feature: design, ask me, build, refactor if needed`. The rest is for people.
pub(super) fn read_ways(text: &str, skills: &[Skill]) -> (Vec<WayOfWorking>, Vec<String>) {
    let (mut ways, mut problems) = (Vec::new(), Vec::new());
    for line in text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
    {
        match read_way(line, skills) {
            Ok(way) => ways.push(way),
            Err(problem) => problems.push(format!("\"{line}\": {problem}")),
        }
    }
    (ways, problems)
}

fn read_way(line: &str, skills: &[Skill]) -> Result<WayOfWorking, String> {
    let (request, steps) = line
        .split_once(':')
        .ok_or("it needs a \":\" between the kind of request and the skills")?;
    let steps = steps.trim();
    let steps = if steps == NO_SKILL {
        Vec::new()
    } else {
        let steps = steps.split(',').map(|step| read_step(step.trim(), skills));
        steps.collect::<Result<_, _>>()?
    };
    Ok(WayOfWorking {
        request: request.trim().into(),
        steps,
    })
}

fn read_step(step: &str, skills: &[Skill]) -> Result<Step, String> {
    if step == ASK {
        return Ok(Step::AskUser);
    }
    let name = SkillName(step.trim_end_matches(IF_NEEDED).into());
    if !skills.iter().any(|skill| skill.name == name) {
        return Err(format!("there is no skill \"{}\"", name.0));
    }
    Ok(if step.ends_with(IF_NEEDED) {
        Step::OpenIfNeeded(name)
    } else {
        Step::Open(name)
    })
}

/// What the model reads.
impl fmt::Display for WayOfWorking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "- {}: {}", self.request, in_words(&self.steps))
    }
}

/// What comes after this skill, one line for each way it is in. Empty when it is in none.
pub fn after(skill: &SkillName, ways: &[WayOfWorking]) -> String {
    let lines = ways.iter().filter_map(|way| {
        let place = way.steps.iter().position(|step| match step {
            Step::Open(name) | Step::OpenIfNeeded(name) => name == skill,
            Step::AskUser => false,
        })?;
        let rest = in_words(&way.steps[place + 1..]);
        Some(format!("- {}: {rest}", way.request))
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn in_words(steps: &[Step]) -> String {
    if steps.is_empty() {
        return "nothing more to open".into();
    }
    let steps = steps.iter().map(|step| match step {
        Step::Open(name) => name.0.clone(),
        Step::OpenIfNeeded(name) => format!("{} if it is needed", name.0),
        Step::AskUser => "show the user the result and wait for their answer".into(),
    });
    steps.collect::<Vec<_>>().join(", then ")
}
