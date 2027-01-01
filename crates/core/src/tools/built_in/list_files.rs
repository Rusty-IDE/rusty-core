//! The tool that shows which files there are.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::answers::file_failed;
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, WorkspacePath},
    tools::{EntryKind, Files, ListEntry, ListQuery, Listing, ToolAbout, TypedTool},
};

/// The most entries in one answer.
const MOST_ENTRIES: usize = 300;

/// Lists files and folders.
pub struct ListFiles {
    files: Arc<dyn Files>,
}

/// What to list.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListArguments {
    /// The folder, relative to the workspace, or a library the project uses, as `library:serde`. Leave it out for the workspace
    /// itself.
    #[serde(default)]
    path: WorkspacePath,
    /// How many levels below the folder to show. 1 when left out, or all levels when `only` is given.
    levels: Option<usize>,
    /// Show only files that match one of these patterns, counted from the folder: `package.json` or `*.rs` at any
    /// level, `src/**/*.{ts,tsx}` below `src`.
    #[serde(default)]
    only: Vec<String>,
}

impl ListFiles {
    /// Lists these files.
    pub fn new(files: Arc<dyn Files>) -> Self {
        Self { files }
    }
}

#[async_trait]
impl TypedTool for ListFiles {
    type Arguments = ListArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("list_files".into()),
            description: "Shows the files and folders in a folder, or finds files by name with `only`. Leaves out what \
                          Git ignores, dependencies, build results and hidden folders."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: ListArguments, scope: &RunScope) -> ToolOutcome {
        let all_levels = if arguments.only.is_empty() {
            1
        } else {
            usize::MAX
        };
        let query = ListQuery {
            folder: arguments.path,
            levels: arguments.levels.unwrap_or(all_levels),
            only: arguments.only,
            limit: MOST_ENTRIES,
        };
        match self.files.list(&query, scope).await {
            Ok(listing) => ToolOutcome::Done {
                text: show(&listing),
                facts: Vec::new(),
            },
            Err(error) => file_failed(&query.folder, &error),
        }
    }
}

fn show(listing: &Listing) -> String {
    if listing.entries.is_empty() {
        return "Nothing found. Files that Git ignores are not shown.".into();
    }
    let line = |entry: &ListEntry| match entry.kind {
        EntryKind::File => entry.path.as_str().to_owned(),
        EntryKind::Folder => format!("{}/", entry.path.as_str()),
    };
    let mut lines: Vec<_> = listing.entries.iter().map(line).collect();
    if listing.left_out > 0 {
        lines.push(format!(
            "[{} more are left out. Ask for a folder further down, fewer levels, or a pattern.]",
            listing.left_out
        ));
    }
    lines.join("\n")
}
