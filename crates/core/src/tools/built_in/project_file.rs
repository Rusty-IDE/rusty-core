//! Reads a file of the project that is no text for the model, such as a program or a plan.

use std::{io, path::Path};

use crate::protocol::WorkspacePath;

/// Its bytes, when there are not more than `largest`. A link must not lead out of the project.
pub(super) fn bytes(project: &Path, path: &WorkspacePath, largest: u64) -> Result<Vec<u8>, String> {
    let name = path.as_str();
    let problem = |error: io::Error| format!("{name}: {error}");
    let file = project.join(name).canonicalize().map_err(problem)?;
    if !file.starts_with(project.canonicalize().map_err(problem)?) {
        return Err(format!("{name} leads out of the workspace."));
    }
    let about = file.metadata().map_err(problem)?;
    if !about.is_file() {
        return Err(format!("{name} is a folder."));
    }
    if about.len() > largest {
        let most = largest / (1024 * 1024);
        return Err(format!("{name} is larger than {most} MB."));
    }
    std::fs::read(file).map_err(problem)
}
