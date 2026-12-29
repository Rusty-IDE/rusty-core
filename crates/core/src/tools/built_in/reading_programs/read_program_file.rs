//! The tool that looks into a compiled program.

use std::{path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use super::{
    code::{code, uses},
    lists::{names, texts},
    open_program::open_program,
    overview::overview,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{ToolAbout, TypedTool},
};

/// The largest file that is read. All of it is in memory while the tool works.
const LARGEST: u64 = 1024 * 1024 * 1024;

/// Reads the programs of a project.
pub struct ReadProgramFile {
    project: Arc<Path>,
}

/// What to look at.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProgramArguments {
    /// The program or library, relative to the workspace.
    path: WorkspacePath,
    /// What to see of it.
    show: View,
    /// For names and texts: only lines with this. For code: the function, by its name or as 0x and its address. For uses:
    /// a part of a name or text, or an address.
    #[serde(default)]
    find: String,
    /// For names and texts: how many lines you have seen already.
    #[serde(default)]
    skip: usize,
    /// Such as arm64 or x86_64, when the file holds more than one. This computer's when left out.
    architecture: Option<String>,
}

/// A view.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum View {
    /// What it is, its libraries and its parts. Begin with this.
    Overview,
    /// Its functions and data, and what it uses of other libraries.
    Names,
    /// Texts in its data, such as messages and addresses of servers.
    Texts,
    /// The instructions of one function, with the names and texts they reach.
    Code,
    /// Which instructions call a function or use a text.
    Uses,
}

impl ReadProgramFile {
    /// Reads programs in the project in this folder.
    pub fn new(project: Arc<Path>) -> Self {
        Self { project }
    }
}

#[async_trait]
impl TypedTool for ReadProgramFile {
    type Arguments = ProgramArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("read_program_file".into()),
            description: "Looks into a compiled program or library of a Mac, Linux or Windows without running it. Use it \
                          when there is no source code, or to see what was really built. A good way: overview, then texts \
                          or names with a word from the question, then uses to find the function, then its code."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(120)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: ProgramArguments, scope: &RunScope) -> ToolOutcome {
        let (project, cancel) = (self.project.clone(), scope.cancel.clone());
        let work = tokio::task::spawn_blocking(move || look(&project, &arguments, &cancel));
        let seen = work
            .await
            .unwrap_or_else(|crash| Err(format!("It could not be read: {crash}.")));
        match seen {
            Ok(text) => ToolOutcome::Done {
                text: text.trim_end().into(),
                facts: Vec::new(),
            },
            Err(text) => ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text,
                facts: Vec::new(),
            },
        }
    }
}

fn look(
    project: &Path,
    arguments: &ProgramArguments,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let find = arguments.find.trim();
    let needs_find = matches!(arguments.show, View::Code | View::Uses);
    if needs_find && find.is_empty() {
        return Err("Say with find which function, name or text you mean.".into());
    }
    let program = open_program(
        read(project, &arguments.path)?,
        arguments.architecture.as_deref(),
    )?;
    match arguments.show {
        View::Overview => Ok(overview(&program)),
        View::Names => Ok(names(&program, find, arguments.skip)),
        View::Texts => Ok(texts(&program, find, arguments.skip)),
        View::Code => code(&program, find),
        View::Uses => uses(&program, find, cancel),
    }
}

/// The bytes of a file in the project. A link must not lead out of it.
fn read(project: &Path, path: &WorkspacePath) -> Result<Vec<u8>, String> {
    let name = path.as_str();
    let problem = |error: std::io::Error| format!("{name}: {error}");
    let file = project.join(name).canonicalize().map_err(problem)?;
    if !file.starts_with(project.canonicalize().map_err(problem)?) {
        return Err(format!("{name} leads out of the workspace."));
    }
    let about = file.metadata().map_err(problem)?;
    if !about.is_file() {
        return Err(format!(
            "{name} is a folder. In an .app, the program is in Contents/MacOS."
        ));
    }
    if about.len() > LARGEST {
        return Err(format!("{name} is larger than 1 GB."));
    }
    std::fs::read(file).map_err(problem)
}
