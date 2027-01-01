//! What is known about profilers.

use std::{collections::HashMap, env::consts::OS, sync::LazyLock};

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{protocol::Command, tools::built_in::running::Program};

/// What to measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Measure {
    /// In which functions the time goes.
    Time,
    /// What makes the data that fills the memory.
    Memory,
}

/// The file `profilers.toml`, which explains each part.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    profiler: Vec<Profiler>,
    starts_others: Vec<StartsOthers>,
}

/// Programs that only start another one, which is the one to measure.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartsOthers {
    programs: Vec<String>,
    instead: String,
}

/// How to measure some programs.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profiler {
    pub name: String,
    /// Empty for every program.
    #[serde(default)]
    programs: Vec<String>,
    first_argument: Option<String>,
    system: Option<String>,
    measures: Measure,
    run: Vec<String>,
    #[serde(default)]
    beside: Vec<String>,
    #[serde(default)]
    report: Vec<String>,
    #[serde(default)]
    pub needs: String,
    #[serde(default)]
    pub script: String,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let file = include_str!("profilers.toml");
    toml::from_str(file).unwrap_or_else(|error| unreachable!("the file is ours: {error}"))
});

/// The one that fits. Otherwise what the model can do.
pub(super) fn profiler_for(
    program: &Program,
    measure: Measure,
) -> Result<&'static Profiler, String> {
    let name = name_of(&program.program);
    let first = program.arguments.first();
    let fits = |profiler: &&Profiler| {
        let is_named =
            profiler.programs.is_empty() || profiler.programs.iter().any(|one| one == name);
        let wants_first = profiler.first_argument.as_ref();
        let on_system = profiler.system.as_ref().is_none_or(|system| system == OS);
        let has_first = wants_first.is_none_or(|wanted| first == Some(wanted));
        is_named && has_first && on_system && profiler.measures == measure
    };
    let mut fitting = KNOWN.profiler.iter().filter(fits);
    let found = fitting.next();
    if found.is_some_and(|profiler| !profiler.programs.is_empty()) {
        return found.ok_or_else(String::new);
    }
    let starts = |known: &&StartsOthers| known.programs.iter().any(|one| one == name);
    if let Some(known) = KNOWN.starts_others.iter().find(starts) {
        return Err(format!(
            "{name} cannot be measured itself. {}",
            known.instead
        ));
    }
    found.ok_or_else(|| format!("No profiler is known for {name} on this system."))
}

/// `python3.12` is `python3`.
fn name_of(program: &str) -> &str {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let file = file.strip_suffix(".exe").unwrap_or(file);
    match file.split_once('.') {
        Some((name, version)) if version.chars().all(|letter| letter.is_ascii_digit()) => name,
        _ => file,
    }
}

/// The commands of one measurement.
pub(super) struct Plan {
    pub run: Command,
    pub beside: Option<Command>,
    pub report: Option<Command>,
}

impl Profiler {
    /// Fills in the words in braces. `words` has all except those that come from the program.
    pub fn plan(&self, program: &Program, mut words: HashMap<&str, String>) -> Plan {
        words.insert("{program}", program.program.clone());
        words.insert("{name}", name_of(&program.program).into());
        let fill = |part: &String| {
            let filled = words.iter();
            filled.fold(part.clone(), |text, (word, value)| {
                text.replace(word, value)
            })
        };
        let command = |parts: &[String]| {
            let mut all = Vec::new();
            for part in parts {
                if part == "{arguments}" {
                    all.extend(program.arguments.iter().cloned());
                } else {
                    all.push(fill(part));
                }
            }
            let mut all = all.into_iter();
            all.next().map(|first| Command {
                program: first,
                arguments: all.collect(),
                folder: program.folder.clone(),
                limits: None,
            })
        };
        Plan {
            run: command(&self.run).unwrap_or_else(|| program.clone().command(None)),
            beside: command(&self.beside),
            report: command(&self.report),
        }
    }
}
