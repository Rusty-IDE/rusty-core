//! The folder of a change, and the files around it.

use std::{collections::BTreeMap, path::PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;

use super::not_yet;
use crate::{
    protocol::{ToolOutcome, WorkspacePath},
    specs::Spec,
    tools::{built_in::answers::file_failed, FileContent, FileError, Workspace},
};

/// Which change is meant.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WhichChange {
    /// The folder of the change, such as `specs/changes/0004-photo-albums`.
    pub change: WorkspacePath,
}

/// A change that is not over.
pub(super) struct ChangeFolder<'a> {
    workspace: &'a Workspace,
    pub path: WorkspacePath,
}

impl<'a> ChangeFolder<'a> {
    /// Fails for a folder that is not in `changes`.
    pub fn new(workspace: &'a Workspace, path: WorkspacePath) -> Result<Self, ToolOutcome> {
        if path.folder().file_name() == "changes" {
            return Ok(Self { workspace, path });
        }
        Err(not_yet(format!(
            "{} is not the folder of a change, such as specs/changes/0004-photo-albums.",
            path.as_str()
        )))
    }

    /// Such as `0004-photo-albums`.
    pub fn name(&self) -> &str {
        self.path.file_name()
    }

    /// The folder with all specs.
    pub fn specs(&self) -> WorkspacePath {
        self.path.folder().folder()
    }

    /// The repository that the change belongs to, or the folder around several.
    pub fn place(&self) -> PathBuf {
        let project = &self.workspace.folder;
        let specs = project.join(self.specs().as_str());
        let mut around = specs.ancestors().skip(1);
        let place = around.find(|folder| {
            let has = |name: &str| folder.join(name).exists();
            has(".git") || has(".rusty") || *folder == &**project
        });
        place.unwrap_or(project).to_owned()
    }

    /// A file of the change.
    pub async fn read(&self, name: &str) -> Result<(WorkspacePath, FileContent), ToolOutcome> {
        let path = inside(&self.path, name)?;
        match self.workspace.files.read(&path).await {
            Ok(content) => Ok((path, content)),
            Err(error) => Err(file_failed(&path, &error)),
        }
    }

    pub async fn spec(&self) -> Result<Spec, ToolOutcome> {
        let (_, content) = self.read("spec.md").await?;
        Ok(Spec::read(&content.text))
    }

    /// The capabilities that the spec names, by name. Those that do not exist yet are left out.
    pub async fn capabilities(
        &self,
        spec: &Spec,
    ) -> Result<BTreeMap<String, FileContent>, ToolOutcome> {
        let mut found = BTreeMap::new();
        for name in spec.capabilities() {
            let path = self.capability(name)?;
            match self.workspace.files.read(&path).await {
                Ok(content) => drop(found.insert(name.to_owned(), content)),
                Err(FileError::NotFound) => {}
                Err(error) => return Err(file_failed(&path, &error)),
            }
        }
        Ok(found)
    }

    /// The file of a capability.
    pub fn capability(&self, name: &str) -> Result<WorkspacePath, ToolOutcome> {
        inside(&self.specs(), &format!("capabilities/{name}/spec.md"))
    }
}

/// A path below a folder.
pub(super) fn inside(folder: &WorkspacePath, path: &str) -> Result<WorkspacePath, ToolOutcome> {
    folder.join(path).map_err(|why| not_yet(why.to_string()))
}
