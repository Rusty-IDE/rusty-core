//! Keeps the errors in files of the project.

use std::{collections::HashMap, path::Path};

use super::Problem;
use crate::{
    protocol::WorkspacePath,
    tools::{built_in::checking::projects::exists, Files},
};

/// How many files are looked for. An output that names more has enough errors without them.
const MOST_FILES: usize = 50;

/// Where commands ran.
#[derive(Clone, Copy)]
pub struct Printed<'a> {
    /// The full path of the workspace.
    pub workspace: &'a Path,
    /// The folder the command ran in.
    pub folder: &'a WorkspacePath,
}

/// The problems whose file is in the workspace, with its path there. Others are in a library, or no files at all.
pub async fn in_project(
    problems: Vec<Problem>,
    printed: Printed<'_>,
    files: &dyn Files,
) -> Vec<(WorkspacePath, Problem)> {
    let mut known = HashMap::<String, Option<WorkspacePath>>::new();
    let mut kept = Vec::new();
    for problem in problems {
        let path = match known.get(&problem.file) {
            Some(path) => path.clone(),
            None if known.len() == MOST_FILES => None,
            None => {
                let path = find(&problem.file, printed, files).await;
                known.insert(problem.file.clone(), path.clone());
                path
            }
        };
        kept.extend(path.map(|path| (path, problem)));
    }
    kept
}

/// Programs print a path from the root of the disk, from the folder they run in, or from one above it: Cargo counts from
/// its workspace, also when it checks only one crate.
async fn find(file: &str, printed: Printed<'_>, files: &dyn Files) -> Option<WorkspacePath> {
    let file = Path::new(file);
    let places: Vec<_> = if file.is_absolute() {
        let inside = file.strip_prefix(printed.workspace).ok()?;
        vec![inside.to_path_buf()]
    } else {
        let folders = Path::new(printed.folder.as_str()).ancestors();
        folders.map(|folder| folder.join(file)).collect()
    };
    for place in places {
        if let Some(path) = without_dots(&place) {
            if exists(files, &path).await {
                return Some(path);
            }
        }
    }
    None
}

/// The path without `..`. `None` when it leads out of the workspace.
fn without_dots(path: &Path) -> Option<WorkspacePath> {
    let mut parts = Vec::new();
    for part in path.to_str()?.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    WorkspacePath::new(parts.join("/")).ok()
}
