//! The tool that looks for mistakes in a spec.

use std::time::Duration;

use async_trait::async_trait;

use super::{
    change_folder::{ChangeFolder, WhichChange},
    report,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome},
    specs::spec_problems,
    tools::{ToolAbout, TypedTool, Workspace},
};

/// Checks `spec.md`.
pub struct CheckSpec {
    workspace: Workspace,
}

impl CheckSpec {
    /// Checks the changes of this workspace.
    pub fn new(workspace: Workspace) -> Self {
        Self { workspace }
    }

    async fn check(&self, which: WhichChange) -> Result<ToolOutcome, ToolOutcome> {
        let change = ChangeFolder::new(&self.workspace, which.change)?;
        let spec = change.spec().await?;
        let capabilities = change.capabilities(&spec).await?.into_iter();
        let capabilities = capabilities.map(|(name, content)| (name, content.text));
        let found = spec_problems(&spec, &capabilities.collect());
        let good = format!(
            "The form is right: {} requirements with {} criteria.",
            spec.requirements.len(),
            spec.criteria().len()
        );
        let next = "Whether these are the right ones, only you and the user can say.";
        Ok(report(&found, &good, next))
    }
}

#[async_trait]
impl TypedTool for CheckSpec {
    type Arguments = WhichChange;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("check_spec".into()),
            description: "Looks for mistakes in the spec.md of a change: headings, numbers, criteria without WHEN and THEN, and names \
                          that the capabilities do not have. Changes nothing."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(30)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, which: WhichChange, _: &RunScope) -> ToolOutcome {
        self.check(which).await.unwrap_or_else(|why| why)
    }
}
