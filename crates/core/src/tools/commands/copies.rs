//! Copies of a repository that tools work in, so that the files of the user stay as they are.

use crate::protocol::Command;

/// Where the copies are. It is hidden and ignored by Git, because the chats are there too.
pub(crate) const COPIES: &str = ".rusty/chats/copies";

/// What moves a copy to another commit, says where it is, and removes it. All of it stays in the copy.
const MOVES: [&[&str]; 7] = [
    &["checkout", "--force", "--detach"],
    &["log", "-1"],
    &["bisect", "start"],
    &["bisect", "good"],
    &["bisect", "bad"],
    &["bisect", "skip"],
    &["worktree", "remove", "--force", "."],
];

/// Whether a command only moves or removes a copy.
pub(super) fn moves_a_copy(command: &Command) -> bool {
    let arguments: Vec<_> = command.arguments.iter().map(String::as_str).collect();
    let inside = command.folder.as_str().strip_prefix(COPIES);
    let is_copy = inside.is_some_and(|rest| rest.starts_with('/'));
    is_copy && command.program == "git" && MOVES.iter().any(|start| arguments.starts_with(start))
}
