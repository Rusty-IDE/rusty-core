//! The tool that ends a change.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{Local, NaiveDate};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    change_folder::{inside, ChangeFolder},
    not_yet,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    specs::{not_shown, spec_problems, with_requirement, with_status, Changed, Spec, Status, Task},
    tools::{
        built_in::answers::file_failed, EntryKind, Expected, FileChange, FileContent, ListQuery,
        ToolAbout, TypedTool, Workspace,
    },
};

/// A change has a handful of files.
const MOST_FILES: usize = 200;

/// Archives changes: all of it in one step, or nothing.
///
/// Known weakness: a change with a file that is no text, such as a picture, has to be moved by hand.
pub struct ArchiveChange {
    workspace: Workspace,
}

/// What to archive.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchivedChange {
    /// The folder of the change, such as `specs/changes/0004-photo-albums`.
    change: WorkspacePath,
    /// For each capability that does not exist yet: its name, and one sentence about what it is for.
    #[serde(default)]
    purposes: BTreeMap<String, String>,
    /// Only when something is still open and the user wants it archived nevertheless: what they said.
    user_agreed: Option<String>,
}

impl ArchiveChange {
    /// Archives the changes of this workspace.
    pub fn new(workspace: Workspace) -> Self {
        Self { workspace }
    }

    async fn archive(
        &self,
        arguments: ArchivedChange,
        scope: &RunScope,
    ) -> Result<ToolOutcome, ToolOutcome> {
        let change = ChangeFolder::new(&self.workspace, arguments.change)?;
        let spec = change.spec().await?;
        let before = change.capabilities(&spec).await?;
        refuse_mistakes(&spec, &before)?;
        let agreed = arguments.user_agreed.as_ref();
        if agreed.is_none_or(|said| said.trim().is_empty()) {
            refuse_open(&change, &spec).await?;
        }
        let today = Local::now().date_naive();
        let after = Capabilities {
            change: &change,
            before: &before,
            purposes: &arguments.purposes,
        };
        let mut changes = after.changes(&spec, today)?;
        let touched: Vec<_> = changes
            .iter()
            .map(|one| one.path().as_str().to_owned())
            .collect();
        let to = format!("archive/{today}-{}", change.name());
        let to = inside(&change.specs(), &to)?;
        changes.extend(self.moved(&change, &to, today, scope).await?);
        let facts = self.workspace.files.change(&changes, scope).await;
        let facts = facts.map_err(|why| ToolOutcome::Failed {
            problem: ToolProblem::WorkFailed,
            text: format!("Nothing was archived: {why}"),
            facts: Vec::new(),
        })?;
        let text = format!(
            "The change is in {} now. Its requirements are in {}. Read them once: they have to make sense without the change.",
            to.as_str(),
            touched.join(" and ")
        );
        Ok(ToolOutcome::Done { text, facts })
    }

    /// Every file of the change at its new place.
    async fn moved(
        &self,
        change: &ChangeFolder<'_>,
        to: &WorkspacePath,
        today: NaiveDate,
        scope: &RunScope,
    ) -> Result<Vec<FileChange>, ToolOutcome> {
        let query = ListQuery {
            folder: change.path.clone(),
            levels: usize::MAX,
            only: Vec::new(),
            limit: MOST_FILES,
        };
        let listed = self.workspace.files.list(&query, scope).await;
        let listed = listed.map_err(|error| file_failed(&change.path, &error))?;
        if listed.left_out > 0 {
            return Err(not_yet(
                "The change has too many files. Move it by hand.".into(),
            ));
        }
        let mut changes = Vec::new();
        for entry in listed.entries {
            let Some(name) = entry.path.below(&change.path) else {
                continue;
            };
            if entry.kind == EntryKind::Folder {
                continue;
            }
            let (path, content) = change.read(name).await?;
            let text = match name {
                "change.md" => with_status(&content.text, Status::Archived, today),
                _ => None,
            };
            changes.push(FileChange::Write {
                path: inside(to, name)?,
                text: text.unwrap_or(content.text),
                expected: Expected::Missing,
            });
            changes.push(FileChange::Delete {
                path,
                expected: content.version,
            });
        }
        Ok(changes)
    }
}

#[async_trait]
impl TypedTool for ArchiveChange {
    type Arguments = ArchivedChange;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("archive_change".into()),
            description: "Archives a change that is built: puts its requirements into the capabilities as its lines Capability: say, sets \
                          its status, and moves its folder into the archive. All of it or nothing. Says what is still open instead \
                          when a task is not ticked or a criterion is not met."
                .into(),
            access: vec![Access::ReadFiles, Access::WriteFiles],
            extra_access: Vec::new(),
            // It is quick, but writing can wait for the user.
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: ArchivedChange, scope: &RunScope) -> ToolOutcome {
        self.archive(arguments, scope)
            .await
            .unwrap_or_else(|why| why)
    }
}

/// What is wrong in the spec would be wrong in the capabilities, too.
fn refuse_mistakes(
    spec: &Spec,
    capabilities: &BTreeMap<String, FileContent>,
) -> Result<(), ToolOutcome> {
    let texts = capabilities
        .iter()
        .map(|(name, one)| (name.clone(), one.text.clone()));
    let mistakes = spec_problems(spec, &texts.collect()).mistakes;
    if mistakes.is_empty() {
        return Ok(());
    }
    Err(not_yet(format!(
        "Nothing was archived. Correct the spec first, or ask the user when it is not clear how:\n- {}",
        mistakes.join("\n- ")
    )))
}

async fn refuse_open(change: &ChangeFolder<'_>, spec: &Spec) -> Result<(), ToolOutcome> {
    let open = still_open(change, spec).await?;
    if open.is_empty() {
        return Ok(());
    }
    Err(not_yet(format!(
        "Nothing was archived, because this is still open:\n- {}\n\nTell the user, and ask whether to archive it nevertheless.",
        open.join("\n- ")
    )))
}

/// Tasks that are not ticked, and criteria that are not met. A file that is missing shows nothing.
async fn still_open(change: &ChangeFolder<'_>, spec: &Spec) -> Result<Vec<String>, ToolOutcome> {
    let (_, tasks) = change.read("tasks.md").await?;
    let tasks = Task::read(&tasks.text).into_iter();
    let open = tasks.filter(|task| !task.is_done);
    let mut open: Vec<_> = open
        .map(|task| format!("Not ticked: {}", task.title()))
        .collect();
    let verification = change.read("verification.md").await;
    let verification = verification.map_or(String::new(), |(_, content)| content.text);
    open.extend(not_shown(&verification, &spec.criteria()));
    Ok(open)
}

/// What becomes of the capabilities.
struct Capabilities<'a> {
    change: &'a ChangeFolder<'a>,
    before: &'a BTreeMap<String, FileContent>,
    purposes: &'a BTreeMap<String, String>,
}

impl Capabilities<'_> {
    fn changes(&self, spec: &Spec, today: NaiveDate) -> Result<Vec<FileChange>, ToolOutcome> {
        let changed = Changed {
            by: self.change.name(),
            day: today,
        };
        let mut texts = BTreeMap::new();
        for requirement in &spec.requirements {
            for becomes in requirement.becomes.iter().flatten() {
                let name = becomes.capability.as_str();
                let text = match texts.remove(name) {
                    Some(text) => text,
                    None => self.text(name)?,
                };
                let text = with_requirement(&text, requirement, becomes, &changed);
                let text = text.map_err(|why| not_yet(format!("Nothing was archived: {why}.")))?;
                texts.insert(name, text);
            }
        }
        let written = texts.into_iter().map(|(name, text)| {
            let before = self.before.get(name);
            let version = before.map(|content| content.version.clone());
            Ok(FileChange::Write {
                path: self.change.capability(name)?,
                text,
                expected: version.map_or(Expected::Missing, Expected::Version),
            })
        });
        written.collect()
    }

    /// The text before this change. A new one begins with what it is for.
    fn text(&self, name: &str) -> Result<String, ToolOutcome> {
        if let Some(content) = self.before.get(name) {
            return Ok(content.text.clone());
        }
        let purpose = self.purposes.get(name).map(|purpose| purpose.trim());
        let Some(purpose) = purpose.filter(|purpose| !purpose.is_empty()) else {
            return Err(not_yet(format!(
                "Nothing was archived. The capability {name} is new, so say in `purposes` what it is for."
            )));
        };
        Ok(format!(
            "# {}\n\nPurpose: {purpose}\n\n## Requirements\n",
            title_of(name)
        ))
    }
}

/// `Photo albums` for `photo-albums`.
fn title_of(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}
