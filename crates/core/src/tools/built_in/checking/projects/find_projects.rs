//! Finds the projects of the workspace.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    known_technologies::Known,
    place::{fits, Place},
    project::{Check, CheckKind, Project},
    project_checks::{project_checks, Extent},
    technology::Technology,
};
use crate::{
    protocol::{RunScope, WorkspacePath},
    tools::{EntryKind, Files, ListQuery},
};

/// How deep projects are looked for. One level is the file itself.
const LEVELS: usize = 5;

/// The most files that are looked at.
const MOST_FILES: usize = 1_000;

/// Folders with copies, samples or results. What looks like a project there is none.
const NO_PROJECTS: &[&str] = &[
    "__fixtures__",
    "build",
    "coverage",
    "example",
    "examples",
    "fixtures",
    "out",
    "sample",
    "samples",
    "template",
    "templates",
    "test-data",
    "testdata",
    "third-party",
    "third_party",
    "vendor",
];

/// The projects, those higher up first. Fails with a text for the model.
///
/// What Git ignores is not looked at, and neither are samples. The folders around the paths in `near` always are,
/// because whoever names a path there means it.
pub async fn find_projects(
    files: &dyn Files,
    near: &[WorkspacePath],
    scope: &RunScope,
) -> Result<Vec<Project>, String> {
    projects_with(&Known::read(files).await?, files, near, scope).await
}

/// The projects that these descriptions find.
pub async fn projects_with(
    known: &Known,
    files: &dyn Files,
    near: &[WorkspacePath],
    scope: &RunScope,
) -> Result<Vec<Project>, String> {
    let folders = folders(known, files, near, scope).await?;
    let mut search = Search {
        files,
        scope,
        folders: &folders,
        wholes: Vec::new(),
        projects: Vec::new(),
    };
    let mut by_depth: Vec<_> = folders.keys().collect();
    by_depth.sort_by_key(|folder| folder.depth());
    for folder in by_depth {
        let mut before = BTreeSet::new();
        for group in known.groups() {
            let mut added = BTreeSet::new();
            for technology in group {
                added.extend(search.add(technology, folder, &before).await);
            }
            before.extend(added);
        }
    }
    Ok(search.projects)
}

/// The files that show a technology, by folder.
async fn folders(
    known: &Known,
    files: &dyn Files,
    near: &[WorkspacePath],
    scope: &RunScope,
) -> Result<BTreeMap<WorkspacePath, Vec<WorkspacePath>>, String> {
    let mut query = ListQuery {
        folder: WorkspacePath::default(),
        levels: LEVELS,
        only: known.found_by(),
        limit: MOST_FILES,
    };
    let everywhere = files.list(&query, scope).await;
    let everywhere =
        everywhere.map_err(|error| format!("The projects cannot be looked for: {error}."))?;
    let mut found: BTreeSet<_> = everywhere.entries.into_iter().collect();
    found.retain(|entry| {
        let mut names = entry.path.as_str().split('/');
        !names.any(|name| NO_PROJECTS.contains(&name))
    });
    query.levels = 1;
    for folder in around(near) {
        query.folder = folder;
        // It can be a file, or gone.
        if let Ok(here) = files.list(&query, scope).await {
            found.extend(here.entries);
        }
    }
    let mut folders = BTreeMap::<_, Vec<_>>::new();
    for entry in found {
        if entry.kind == EntryKind::File {
            folders
                .entry(entry.path.folder())
                .or_default()
                .push(entry.path);
        }
    }
    Ok(folders)
}

/// These paths and every folder above them, without the workspace folder.
fn around(paths: &[WorkspacePath]) -> BTreeSet<WorkspacePath> {
    let mut all = BTreeSet::new();
    for path in paths {
        let mut path = path.clone();
        while path != WorkspacePath::default() && all.insert(path.clone()) {
            path = path.folder();
        }
    }
    all
}

/// The folder the checks belong to, the project that covers it, and the checks.
type Found = (WorkspacePath, Option<WorkspacePath>, Vec<Check>);

struct Search<'a> {
    files: &'a dyn Files,
    scope: &'a RunScope,
    folders: &'a BTreeMap<WorkspacePath, Vec<WorkspacePath>>,
    /// The projects that cover others.
    wholes: Vec<(&'a Technology, Place<'a>)>,
    projects: Vec<Project>,
}

impl<'a> Search<'a> {
    /// Adds what this technology finds in a folder. Leaves out the kinds of checks that are there already, and returns
    /// those it added.
    async fn add(
        &mut self,
        technology: &'a Technology,
        folder: &WorkspacePath,
        before: &BTreeSet<CheckKind>,
    ) -> Vec<CheckKind> {
        let found: Vec<_> = self.folders[folder]
            .iter()
            .filter(|path| fits(&technology.found_by, path))
            .cloned()
            .collect();
        if found.is_empty() {
            return Vec::new();
        }
        let covered = self.as_part(technology, folder).await;
        let (owner, part_of, mut checks) = match covered {
            Some(part) => part,
            None => self.by_itself(technology, folder, found).await,
        };
        checks.retain(|check| !before.contains(&check.kind));
        let kinds = checks.iter().map(|check| check.kind).collect();
        self.put(owner, part_of, &technology.name, checks);
        kinds
    }

    /// What to add when a project higher up covers this folder.
    async fn as_part(&self, technology: &Technology, folder: &WorkspacePath) -> Option<Found> {
        let (_, place) = self.wholes.iter().find(|(of, place)| {
            of.name == technology.name && folder != &place.folder && covers(of, place, folder)
        })?;
        let checks = project_checks(technology, place, &Extent::Part(folder)).await;
        Some((folder.clone(), Some(place.folder.clone()), checks))
    }

    /// What to add for a project of its own.
    async fn by_itself(
        &mut self,
        technology: &'a Technology,
        folder: &WorkspacePath,
        found: Vec<WorkspacePath>,
    ) -> Found {
        let place = Place::read(self.files, self.scope, folder, found).await;
        let owner = if place.has(&technology.joins_parent_when).await {
            folder.folder()
        } else {
            folder.clone()
        };
        let is_whole = match &technology.whole {
            Some(whole) => place.has(&whole.when).await,
            None => false,
        };
        let extent = if is_whole {
            Extent::Whole
        } else {
            Extent::Alone
        };
        let checks = project_checks(technology, &place, &extent).await;
        if is_whole {
            self.wholes.push((technology, place));
        }
        (owner, None, checks)
    }

    /// Adds checks to the project of this folder, which can be new.
    fn put(
        &mut self,
        folder: WorkspacePath,
        part_of: Option<WorkspacePath>,
        technology: &str,
        checks: Vec<Check>,
    ) {
        let same = |project: &&mut Project| project.folder == folder && project.part_of == part_of;
        match self.projects.iter_mut().find(same) {
            Some(project) => {
                project.technologies.push(technology.into());
                project.checks.extend(checks);
            }
            None => self.projects.push(Project {
                folder,
                technologies: vec![technology.into()],
                checks,
                part_of,
            }),
        }
    }
}

/// Whether a project covers what is in a folder below it.
fn covers(technology: &Technology, place: &Place<'_>, folder: &WorkspacePath) -> bool {
    let Some(below) = folder.below(&place.folder) else {
        return false;
    };
    let list = technology
        .whole
        .as_ref()
        .and_then(|whole| whole.leaves_out.as_ref());
    let left_out = list.and_then(|list| {
        // From `exclude = [` to the end of the list.
        let (_, after) = place.text.split_once(&format!("\n{list} = ["))?;
        after.split_once(']').map(|(names, _)| names)
    });
    !left_out.is_some_and(|names| {
        let mut folders = names.split(['"', '\'']);
        folders.any(|name| {
            !name.is_empty() && (below == name || below.starts_with(&format!("{name}/")))
        })
    })
}
