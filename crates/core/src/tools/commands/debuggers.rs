//! The debuggers we know.

use super::risk::program_name;
use crate::protocol::Command;

/// A debugger that is used by typing lines into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Debugger {
    /// Java, and other languages that run on it.
    Jdb,
    /// JavaScript in Node.
    Node,
    /// Python.
    Pdb,
    /// Go.
    Delve,
    /// Native code.
    Gdb,
    /// Native code, mostly on a Mac.
    Lldb,
}

/// Which debugger this command starts. `None` for any other program.
pub fn debugger_of(command: &Command) -> Option<Debugger> {
    let first = command.arguments.first().map(String::as_str);
    let runs_pdb = command.arguments.windows(2).any(|two| two == ["-m", "pdb"]);
    match program_name(command).as_str() {
        "jdb" => Some(Debugger::Jdb),
        "node" if first == Some("inspect") => Some(Debugger::Node),
        "pdb" | "pdb3" => Some(Debugger::Pdb),
        name if name.starts_with("python") && runs_pdb => Some(Debugger::Pdb),
        "dlv" => Some(Debugger::Delve),
        "gdb" | "rust-gdb" => Some(Debugger::Gdb),
        "lldb" | "rust-lldb" => Some(Debugger::Lldb),
        _ => None,
    }
}
