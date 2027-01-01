//! Finds the skills of a project.

use std::{fs, io, path::Path};

use super::{
    skill_file::{ignored_line, read_old_skill, read_skill},
    ways_of_working::{read_ways, USUAL_WAYS, WAYS_FILE},
};
use crate::protocol::{Origin, Reason, Skill, SkillName, WayOfWorking};

const FOLDER: &str = ".rusty/skills";

const BUILT_IN: [&str; 19] = [
    include_str!("built_in/build.md"),
    include_str!("built_in/architecture.md"),
    include_str!("built_in/design.md"),
    include_str!("built_in/investigation.md"),
    include_str!("built_in/fix.md"),
    include_str!("built_in/refactor.md"),
    include_str!("built_in/performance.md"),
    include_str!("built_in/review.md"),
    include_str!("built_in/infrastructure.md"),
    include_str!("built_in/guidelines.md"),
    include_str!("built_in/workflow-author.md"),
    include_str!("built_in/spec-write.md"),
    include_str!("built_in/spec-design.md"),
    include_str!("built_in/spec-build.md"),
    include_str!("built_in/spec-archive.md"),
    include_str!("built_in/long-task.md"),
    include_str!("built_in/setup.md"),
    include_str!("built_in/upgrade.md"),
    include_str!("built_in/long-build.md"),
];

/// The skills of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundSkills {
    /// Those that can be used, each name once.
    pub skills: Vec<Skill>,
    /// In which order they follow each other.
    pub ways: Vec<WayOfWorking>,
    /// What is wrong with the others and with the order, with the path of the file.
    pub problems: Vec<Reason>,
}

/// The built-in skills and those of the project, always in the same order. It reads files, so it can take a moment.
///
/// A skill of the project takes the place of a built-in one with the same name, except `build`.
pub fn find_skills(project: &Path) -> FoundSkills {
    let mut found = all_skills(project);
    let text = match fs::read_to_string(project.join(WAYS_FILE)) {
        Ok(text) => text,
        Err(problem) => {
            if problem.kind() != io::ErrorKind::NotFound {
                found.problem(WAYS_FILE, &problem.to_string());
            }
            USUAL_WAYS.into()
        }
    };
    let (ways, problems) = read_ways(&text, &found.skills);
    found.ways = ways;
    for problem in problems {
        found.problem(WAYS_FILE, &problem);
    }
    found
}

fn all_skills(project: &Path) -> FoundSkills {
    let built_in = BUILT_IN
        .iter()
        .filter_map(|text| read_skill(text, Origin::BuiltIn).ok()?);
    let mut found = FoundSkills {
        skills: built_in.collect(),
        ..FoundSkills::default()
    };
    let entries = match fs::read_dir(project.join(FOLDER)) {
        Ok(entries) => entries,
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => return found,
        Err(problem) => {
            found.problem(FOLDER, &problem.to_string());
            return found;
        }
    };
    let mut names: Vec<_> = entries.flatten().map(|entry| entry.file_name()).collect();
    names.sort();
    for name in names {
        let name = name.to_string_lossy();
        let path = if name.ends_with(".json") {
            format!("{FOLDER}/{name}")
        } else {
            format!("{FOLDER}/{name}/SKILL.md")
        };
        if let Err(problem) = found.read(project, &path) {
            found.problem(&path, &problem);
        }
    }
    found
}

/// `None` when there is no such file.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(problem) => {
            use io::ErrorKind::{NotADirectory, NotFound};
            let is_other_file = matches!(problem.kind(), NotFound | NotADirectory);
            if is_other_file {
                Ok(None)
            } else {
                Err(problem.to_string())
            }
        }
    }
}

impl FoundSkills {
    fn problem(&mut self, path: &str, problem: &str) {
        self.problems.push(Reason(format!("{path}: {problem}")));
    }

    /// Adds the skill in this file. The skill is used too when a line of its head is ignored, but the user is told.
    fn read(&mut self, project: &Path, path: &str) -> Result<(), String> {
        let Some(text) = text_of(&project.join(path))? else {
            return Ok(());
        };
        if path.ends_with(".json") {
            return self.add(read_old_skill(&text)?);
        }
        let Some(skill) = read_skill(&text, Origin::Project)? else {
            return Ok(());
        };
        if let Some(line) = ignored_line(&text) {
            let problem = format!(
                "a line of its head is ignored, because it belongs to nothing. Indent it, or write the value in one line: {line}"
            );
            self.problem(path, &problem);
        }
        self.add(skill)
    }

    fn add(&mut self, skill: Skill) -> Result<(), String> {
        let name = &skill.name.0;
        if skill.name == SkillName::usual() {
            return Err(format!("the name \"{name}\" is taken. Give it another one"));
        }
        let known = self
            .skills
            .iter_mut()
            .find(|known| known.name == skill.name);
        match known {
            Some(known) if known.origin == Origin::BuiltIn => {
                let tools = std::mem::take(&mut known.tools);
                *known = Skill { tools, ..skill };
            }
            Some(_) => return Err(format!("another skill is called \"{name}\" too")),
            None => self.skills.push(skill),
        }
        Ok(())
    }
}
