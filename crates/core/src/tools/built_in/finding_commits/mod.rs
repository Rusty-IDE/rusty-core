//! Finding the commit that broke something.
//!
//! `find_commit.rs` is the tool. `copy.rs` makes a copy of the repository (a worktree of Git) and moves it, so the files of the
//! user stay as they are. `trial.rs` says whether the mistake is in the commit the copy is at. Git itself chooses which commit to
//! try next, because it knows how to go through branches.
//!
//! The tool first tries both ends. Without that, a test that fails for another reason, such as a missing setting, would name an
//! innocent commit.
//!
//! Known weaknesses: submodules are empty in the copy. What Git ignores is not in it either, such as settings and downloaded
//! libraries, so some projects need `prepare` for each commit. A copy stays when Rusty is killed; it is removed a day later.

mod copy;
mod find_commit;
#[cfg(test)]
mod tests;
mod trial;

pub use find_commit::FindCommit;
