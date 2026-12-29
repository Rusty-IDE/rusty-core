//! Looking into programs: small ones that are kept here for Linux and Windows, and those this Mac makes.

mod answers;
mod instructions;
#[cfg(target_os = "macos")]
mod mac;
mod refusals;

use std::{fs, path::Path, sync::Arc};

use serde_json::{json, Value};

use super::ReadProgramFile;
use crate::{
    protocol::{CallId, Tool, ToolCall, ToolName, ToolOutcome},
    test_support::{new_folder, run_scope},
    tools::Typed,
};

const LINUX: &[u8] = include_bytes!("programs/linux_x86_64.so");
const LINUX_ARM: &[u8] = include_bytes!("programs/linux_arm64.so");
const WINDOWS: &[u8] = include_bytes!("programs/windows_x86_64.dll");

async fn look(folder: &Path, arguments: Value) -> ToolOutcome {
    let id = CallId("1".into());
    let call = ToolCall {
        call: id.clone(),
        tool: ToolName("read_program_file".into()),
        arguments,
    };
    let tool = Typed::new(ReadProgramFile::new(Arc::from(folder)));
    tool.check(&call.arguments).expect("the form is right");
    tool.run(call, &run_scope().for_call(id, Vec::new())).await
}

/// What the model reads when it goes well.
async fn seen_in(folder: &Path, arguments: Value) -> String {
    let outcome = look(folder, arguments).await;
    let ToolOutcome::Done { text, .. } = outcome else {
        panic!("{outcome:?}");
    };
    text
}

async fn seen(program: &[u8], show: &str, find: &str) -> String {
    let folder = new_folder();
    fs::write(folder.path().join("program"), program).expect("it is ours");
    let arguments = json!({"path": "program", "show": show, "find": find});
    seen_in(folder.path(), arguments).await
}

/// What the model reads when it goes wrong.
async fn refused(folder: &Path, arguments: Value) -> String {
    let outcome = look(folder, arguments).await;
    let ToolOutcome::Failed { text, .. } = outcome else {
        panic!("{outcome:?}");
    };
    text
}

fn assert_has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part:?} in:\n{text}");
    }
}
