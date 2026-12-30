//! The tool that reads a plan.

use std::{path::Path, sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{plan::Plan, written::write};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{built_in::project_file::bytes, ToolAbout, TypedTool},
};

/// The largest plan that is read.
const LARGEST: u64 = 200 * 1024 * 1024;

/// Reads the plans of a project.
pub struct ReadPlan {
    project: Arc<Path>,
}

/// Which plan.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanArguments {
    /// The JSON file that `terraform show -json` wrote.
    path: WorkspacePath,
    /// Only resources with this in their address, such as `module.db`. They are shown with all settings.
    #[serde(default)]
    find: String,
}

impl ReadPlan {
    /// Reads plans in the project in this folder.
    pub fn new(project: Arc<Path>) -> Self {
        Self { project }
    }
}

#[async_trait]
impl TypedTool for ReadPlan {
    type Arguments = PlanArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("read_plan".into()),
            description: "Tells what a plan of Terraform or OpenTofu would do: first what it destroys or makes again and which \
                          setting causes that, then what it changes and creates, and what somebody changed by hand. Secrets are \
                          left out. Use it instead of reading the output of plan. First save the plan with `terraform plan \
                          -out=.terraform/rusty.plan`, then turn it into JSON with `terraform show -json \
                          .terraform/rusty.plan > .terraform/rusty.json`."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: PlanArguments, _: &RunScope) -> ToolOutcome {
        let project = self.project.clone();
        let work = tokio::task::spawn_blocking(move || {
            let plan = Plan::read(&bytes(&project, &arguments.path, LARGEST)?)?;
            Ok(write(&plan, arguments.find.trim()))
        });
        let read = work
            .await
            .unwrap_or_else(|crash| Err(format!("It could not be read: {crash}.")));
        match read {
            Ok(text) => ToolOutcome::Done {
                text,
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
