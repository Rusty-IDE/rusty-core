//! A path that cannot point outside the workspace.

use std::path::{Component, Path};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A path relative to the workspace folder.
///
/// It can only be created through [`WorkspacePath::new`], so a tool never receives an absolute path or
/// one that climbs out with `..`. The check reads the text only: a link inside the workspace can still
/// lead outside, and `Files` must refuse that when it opens the file.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
pub struct WorkspacePath(String);

/// The path is absolute or leaves the workspace.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("'{path}' is not a path inside the workspace")]
pub struct InvalidPath {
    /// The path as it was given.
    pub path: String,
}

impl WorkspacePath {
    /// Accepts a relative path without `..`. An empty path or `.` is the workspace folder itself.
    pub fn new(path: impl Into<String>) -> Result<Self, InvalidPath> {
        let path = path.into();
        let mut parts = Vec::new();
        for part in Path::new(&path).components() {
            match part {
                Component::Normal(name) => parts.push(name.to_string_lossy()),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(InvalidPath { path });
                }
            }
        }
        if parts.is_empty() {
            parts.push(".".into());
        }
        Ok(Self(parts.join("/")))
    }

    /// The path as text, relative to the workspace folder, which is `.` itself.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path of something in this folder. `path` counts from here.
    pub fn join(&self, path: &str) -> Result<Self, InvalidPath> {
        Self::new(format!("{}/{path}", self.0))
    }

    /// The folder it is in. The workspace folder is in itself.
    pub fn folder(&self) -> Self {
        let folder = self.0.rsplit_once('/').map(|(folder, _)| folder);
        folder.map_or_else(Self::default, |folder| Self(folder.into()))
    }

    /// Its last part.
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    /// The path counted from this folder. `None` when it is not in it. A folder is in itself, as `.`.
    pub fn below(&self, folder: &Self) -> Option<&str> {
        if folder.0 == "." {
            Some(&self.0)
        } else if self == folder {
            Some(".")
        } else {
            self.0.strip_prefix(&folder.0)?.strip_prefix('/')
        }
    }

    /// How many folders it is below the workspace folder.
    pub fn depth(&self) -> usize {
        if self.0 == "." {
            0
        } else {
            self.0.split('/').count()
        }
    }
}

/// The workspace folder itself.
impl Default for WorkspacePath {
    fn default() -> Self {
        Self(".".into())
    }
}

impl TryFrom<String> for WorkspacePath {
    type Error = InvalidPath;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        Self::new(path)
    }
}

impl From<WorkspacePath> for String {
    fn from(path: WorkspacePath) -> Self {
        path.0
    }
}
