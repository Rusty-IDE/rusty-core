//! Picks the checks that a call or a changed file means.

use super::project::{Check, CheckKind, Project};
use crate::protocol::{CheckCovers, WorkspacePath};

/// The checks to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    /// The project they are for.
    pub project: WorkspacePath,
    /// What they find out.
    pub kind: CheckKind,
    /// The commands.
    pub checks: Vec<Check>,
    /// How much of the project they look at.
    pub covers: CheckCovers,
}

/// The checks of the project a path means. Fails with a text for the model when it means none, or more than one.
///
/// A path means the project in that folder, or else those below it, or else the one it is in.
pub fn checks_for(
    projects: &[Project],
    kind: CheckKind,
    path: &WorkspacePath,
) -> Result<Chosen, String> {
    let has_it = |project: &&Project| project.checks.iter().any(|check| check.kind == kind);
    let fitting = meant(projects, path)
        .into_iter()
        .map(|projects| projects.into_iter().filter(has_it).collect::<Vec<_>>())
        .find(|projects| !projects.is_empty())
        .ok_or_else(|| no_such_check(projects, kind))?;
    let project = fitting[0];
    if fitting.iter().any(|other| other.folder != project.folder) {
        let folders: Vec<_> = fitting
            .iter()
            .map(|project| project.folder.as_str())
            .collect();
        return Err(format!(
            "Several projects have the check {}: {}. Give the path of one.",
            kind.name(),
            folders.join(", ")
        ));
    }
    let checks = fitting.iter().flat_map(|project| &project.checks);
    let is_part = fitting.iter().any(|project| project.part_of.is_some());
    Ok(Chosen {
        project: project.folder.clone(),
        kind,
        checks: checks.filter(|check| check.kind == kind).cloned().collect(),
        covers: if is_part {
            CheckCovers::Part
        } else {
            CheckCovers::Everything
        },
    })
}

/// The projects a path can mean, the most likely first: in that folder, below it, and around it.
fn meant<'a>(projects: &'a [Project], path: &WorkspacePath) -> [Vec<&'a Project>; 3] {
    let in_folder = projects.iter().filter(|project| project.folder == *path);
    let below = projects
        .iter()
        .filter(|project| project.part_of.is_none() && project.folder.below(path).is_some());
    let around = projects
        .iter()
        .filter(|project| path.below(&project.folder).is_some());
    let closest = around.max_by_key(|project| project.folder.depth());
    [
        in_folder.collect(),
        below.collect(),
        closest.into_iter().collect(),
    ]
}

fn no_such_check(projects: &[Project], kind: CheckKind) -> String {
    let known: Vec<_> = projects
        .iter()
        .filter(|project| project.part_of.is_none())
        .map(|project| {
            let has = |kind: &CheckKind| project.checks.iter().any(|check| check.kind == *kind);
            let kinds: Vec<_> = CheckKind::ALL
                .into_iter()
                .filter(has)
                .map(CheckKind::name)
                .collect();
            let kinds = if kinds.is_empty() {
                "none".into()
            } else {
                kinds.join(", ")
            };
            format!("{} has {kinds}", project.folder.as_str())
        })
        .collect();
    let known = if known.is_empty() {
        "No project was recognised here".into()
    } else {
        format!("The checks known here: {}", known.join("; "))
    };
    format!(
        "Nobody knows yet how to {} this. {known}. Find out how the project does it: look at its README, its CI files \
         and what it is built with, and search the web when that is not enough and you can. Then save it with \
         save_checks and call run_check again.",
        kind.name()
    )
}

/// The checks of the first of these kinds that covers a file, and the project they belong to. A file belongs to the
/// closest folder that has one, so a file of the web half of an app does not start the checks of its other half.
pub fn checks_of_file<'a>(
    projects: &'a [Project],
    kinds: &[CheckKind],
    file: &WorkspacePath,
) -> Vec<(&'a WorkspacePath, &'a Check)> {
    let covering: Vec<_> = projects
        .iter()
        .filter(|project| project.part_of.is_none())
        .flat_map(|project| {
            project
                .checks
                .iter()
                .map(move |check| (&project.folder, check))
        })
        .filter(|(_, check)| kinds.contains(&check.kind) && file.below(&check.folder).is_some())
        .collect();
    let closest = covering.iter().map(|(_, check)| check.folder.depth()).max();
    let close: Vec<_> = covering
        .into_iter()
        .filter(|(_, check)| Some(check.folder.depth()) == closest)
        .collect();
    let of_kind = |kind: &CheckKind| -> Vec<_> {
        close
            .iter()
            .copied()
            .filter(|(_, check)| check.kind == *kind)
            .collect()
    };
    let mut by_kind = kinds.iter().map(of_kind);
    by_kind
        .find(|checks| !checks.is_empty())
        .unwrap_or_default()
}
