//! Turns a description into the commands of one project.

use super::{
    place::{holds_word, Place},
    project::{Check, CheckKind},
    tasks::task_for,
    technology::{Choices, OneTest, Technology},
};
use crate::protocol::WorkspacePath;

/// How much a project covers.
pub enum Extent<'a> {
    /// Only itself.
    Alone,
    /// Itself and the projects below it.
    Whole,
    /// It is this part of the place.
    Part(&'a WorkspacePath),
}

/// The checks this technology has for the project in a place.
pub async fn project_checks(
    technology: &Technology,
    place: &Place<'_>,
    extent: &Extent<'_>,
) -> Vec<Check> {
    let mut checks = Vec::new();
    for kind in CheckKind::ALL {
        let Some((words, runs)) = words(technology, kind, place).await else {
            continue;
        };
        let mut words = with_program(technology, place, words).await;
        let folder = narrowed(technology, extent, place, &mut words);
        let one_test = (kind == CheckKind::Test)
            .then(|| runner(technology, &words, &runs))
            .flatten();
        words.extend(one_test.iter().flat_map(|runner| runner.always.clone()));
        checks.push(Check {
            kind,
            words,
            folder,
            one_test,
        });
    }
    checks
}

/// The command as the description has it, and what the task runs when it is one.
async fn words(
    technology: &Technology,
    kind: CheckKind,
    place: &Place<'_>,
) -> Option<(Vec<String>, String)> {
    if let Some(tasks) = &technology.tasks {
        if let Some(task) = task_for(kind, tasks.list, &place.text) {
            let words = tasks.run.iter();
            let words = words.map(|word| word.replace("{task}", &task.name));
            return Some((words.collect(), task.runs));
        }
    }
    let words = match technology.choices(kind)? {
        Choices::One(words) => Some(words.clone()),
        Choices::FirstOf(choices) => {
            let mut chosen = None;
            for choice in choices {
                if choice.when.is_empty() || place.has(&choice.when).await {
                    chosen = Some(choice.run.clone());
                    break;
                }
            }
            chosen
        }
    };
    words.map(|words| (words, String::new()))
}

/// The command with the program this project really uses, such as `./gradlew`.
async fn with_program(
    technology: &Technology,
    place: &Place<'_>,
    mut words: Vec<String>,
) -> Vec<String> {
    for other in &technology.program {
        let is_meant = words.first() == Some(&other.name);
        if is_meant && (place.has(&other.when).await || place.has_above(&other.when_above).await) {
            words.splice(..1, other.words.clone());
        }
    }
    words
}

/// Makes the command cover the project and nothing else. Returns the folder to run it in.
fn narrowed(
    technology: &Technology,
    extent: &Extent<'_>,
    place: &Place<'_>,
    words: &mut Vec<String>,
) -> WorkspacePath {
    let whole = technology.whole.as_ref();
    let all = match extent {
        Extent::Whole => whole.map(|whole| whole.all.clone()).unwrap_or_default(),
        Extent::Alone | Extent::Part(_) => Vec::new(),
    };
    if let Some(at) = words.iter().position(|word| word == "{all}") {
        words.splice(at..=at, all);
    }
    let Extent::Part(part) = extent else {
        return place.folder.clone();
    };
    let added = whole.map(|whole| whole.part.as_slice()).unwrap_or_default();
    if added.is_empty() {
        return (*part).clone();
    }
    let below = part.below(&place.folder).unwrap_or(".");
    words.extend(added.iter().map(|word| word.replace("{part}", below)));
    place.folder.clone()
}

/// How one test is run. The runner of a script must be in its last command, because only that one is given more
/// arguments.
fn runner(technology: &Technology, words: &[String], runs: &str) -> Option<OneTest> {
    let last = runs.rsplit(['&', ';', '|']).next().unwrap_or_default();
    let command = format!("{} {last}", words.join(" "));
    let is_used = |one_test: &&OneTest| {
        let runner = one_test.runner.as_ref();
        runner.is_none_or(|runner| holds_word(&command, runner))
    };
    technology.one_test.iter().find(is_used).cloned()
}
