//! How workflow files are read, and what the model reads about them.

mod files;
mod told;
mod understood;

use super::workflow_file::read_workflow;
use crate::protocol::{Workflow, WorkflowName};

/// A release, as a user would write it.
const RELEASE: &str = "\
# Release a new version

Raise the version by one patch, unless I say another one.

## Check
Build and test everything.
- first the core
- done when: `npm test -- --reporter 'one line'` in rusty-ide
- Done when: `cargo test`

## Tag
Write `{version}` into the files and tag it.
- Ask me.

## Publish
Push {version}. Ask me when the build fails.
- ask me if a file looks unfinished
- done when: `gh release view v{version} --repo me/{repo}` in `rusty-ide`
";

fn read(text: &str) -> Result<Workflow, Vec<String>> {
    read_workflow(WorkflowName("release".into()), text)
}

fn release() -> Workflow {
    read(RELEASE).expect("it is right")
}
