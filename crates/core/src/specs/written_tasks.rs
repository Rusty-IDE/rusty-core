//! Looks for mistakes in the tasks.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use super::{as_command, base_of, Found, Task};

/// A small model does a larger task badly.
const MOST_IN_TASK: usize = 4;
/// A review looks at a whole phase.
const MOST_IN_PHASE: usize = 8;

/// Where the change will be built.
pub(crate) struct Project<'a> {
    /// The repository of the change.
    pub place: &'a Path,
    /// Whether a program can be run in a folder.
    pub has_program: &'a dyn Fn(&str, &Path) -> bool,
}

/// What is wrong with the tasks for these criteria. What is done already is no longer looked at closely.
pub(crate) fn task_problems(tasks: &[Task], criteria: &[u32], project: &Project<'_>) -> Found {
    let mut found = Found::default();
    if tasks.is_empty() {
        let form = "There is no task, such as \"- [ ] **T1** Store the name. R1 (C1)\".";
        found.mistakes.push(form.into());
        return found;
    }
    found.mistakes.extend(uncovered(tasks, criteria));
    found.mistakes.extend(order(tasks));
    let base = base_of(project.place, tasks);
    let mut made = BTreeSet::new();
    for task in tasks {
        let files = task.files();
        made.extend(
            files
                .iter()
                .filter(|file| file.is_new)
                .map(|file| file.path),
        );
        if task.is_done {
            continue;
        }
        let missing = files
            .iter()
            .filter(|file| !made.contains(file.path) && !base.join(file.path).exists());
        found.mistakes.extend(missing.map(|file| {
            format!("{}: {} does not exist in {}. Correct the path, or write (new) after it when the task makes it.", name_of(task), file.path, base.display())
        }));
        checks(task, &base, project, &mut found);
        found.hints.extend(too_large(task));
    }
    found.hints.extend(long_phases(tasks));
    found
}

fn uncovered(tasks: &[Task], criteria: &[u32]) -> Vec<String> {
    let named: BTreeSet<_> = tasks.iter().flat_map(Task::criteria).collect();
    let missing = criteria.iter().filter(|number| !named.contains(number));
    let missing = missing.map(|number| format!("No task names C{number}."));
    let unknown = named.iter().filter(|number| !criteria.contains(number));
    let unknown = unknown.map(|number| format!("A task names C{number}, but the spec has none."));
    missing.chain(unknown).collect()
}

/// Names, and what has to be done before.
fn order(tasks: &[Task]) -> Vec<String> {
    let mut before = BTreeSet::new();
    let mut mistakes = Vec::new();
    for task in tasks {
        let (id, name) = (task.id(), name_of(task));
        if id.is_empty() {
            mistakes.push(format!("{name} has no name, such as **T1**."));
        } else if !before.insert(id) {
            mistakes.push(format!("{id} is there twice."));
        }
        if !task.is_done && task.criteria().is_empty() {
            mistakes.push(format!("{name} names no criterion, such as R1 (C1)."));
        }
        let later = task.after().into_iter();
        let later = later.filter(|other| *other == id || !before.contains(other));
        mistakes.extend(
            later.map(|other| format!("{name} comes after {other}, which is not above it.")),
        );
    }
    mistakes
}

fn checks(task: &Task, base: &Path, project: &Project<'_>, found: &mut Found) {
    let name = name_of(task);
    let checks = task.checks(base);
    if checks.is_empty() {
        let form = "has no command that checks it, such as Check: `npm test` in web.";
        found.mistakes.push(format!("{name} {form}"));
    }
    for check in checks {
        let Some((program, _)) = as_command(&check.command) else {
            let command = &check.command;
            found.mistakes.push(format!(
                "{name}: {command} cannot be read. Is a quote not closed?"
            ));
            continue;
        };
        if !(project.has_program)(&program, &check.folder) {
            found
                .hints
                .push(format!("{name}: the program {program} was not found."));
        }
    }
}

fn too_large(task: &Task) -> Option<String> {
    let (files, criteria) = (task.files().len(), task.criteria().len());
    (files > MOST_IN_TASK || criteria > MOST_IN_TASK).then(|| {
        format!(
            "{} changes {files} files for {criteria} criteria. Can it be two tasks?",
            name_of(task)
        )
    })
}

fn long_phases(tasks: &[Task]) -> Vec<String> {
    let mut phases = BTreeMap::<_, usize>::new();
    for task in tasks.iter().filter(|task| !task.is_done) {
        *phases.entry(task.phase.as_str()).or_default() += 1;
    }
    let long = phases
        .into_iter()
        .filter(|(_, tasks)| *tasks > MOST_IN_PHASE);
    long.map(|(phase, tasks)| {
        format!(
            "The phase \"{phase}\" has {tasks} tasks. It is reviewed as one piece, so make two."
        )
    })
    .collect()
}

fn name_of(task: &Task) -> String {
    match task.id() {
        "" => format!("The task \"{}\"", task.title()),
        id => id.into(),
    }
}
