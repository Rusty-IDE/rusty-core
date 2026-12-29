//! Finds the projects of a workspace and how each is checked.
//!
//! A technology, such as Cargo or .NET, is a description and not code: which file shows it, and the command for each
//! check. Ours are in `technologies`, one TOML file each. `.rusty/checks.toml` of the workspace holds the ones a model
//! or a person added, in the same form, and those win.
//!
//! `technology.rs` says what a description can hold, `known_technologies.rs` reads them, `place.rs` looks at one folder,
//! `project_checks.rs` turns a description into commands and `tasks.rs` reads the task names of files such as
//! `package.json`. `find_projects.rs` puts it together, `choose.rs` picks the checks that are meant, and `one_test.rs`
//! narrows them.
//!
//! To support a technology for everybody, add its file and name it in `known_technologies.rs`.

mod choose;
mod find_projects;
mod known_technologies;
mod one_test;
mod place;
mod project;
mod project_checks;
mod tasks;
mod technology;

pub use choose::{checks_for, checks_of_file, Chosen};
pub use find_projects::{find_projects, projects_with};
pub use known_technologies::{Known, SAVED};
pub use one_test::{only_test, WantedTest};
pub use place::exists;
pub use project::{Check, CheckKind, Project};
pub use technology::OneTest;
