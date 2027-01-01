//! The sources of the libraries a project uses, so that the agent reads how one works and does not guess.
//!
//! A path such as `library:serde/src/lib.rs` leads into the library. Every file tool takes one, and nothing there can be
//! changed. `with_libraries.rs` stands in front of the real files and follows such paths. `find_library.rs` finds the folder:
//! `places.toml` says for each kind of project where its libraries lie and where the lock file names their version.
//! `patterns.rs` reads such a place, and `archives.rs` unpacks the sources of Java libraries
//! with `zip.rs`.
//!
//! Nothing is downloaded, and no program is started. Nobody is asked, because these are copies of published code, and only
//! folders that `places.toml` names can be reached.
//!
//! Known weaknesses: an environment of Python that is not in the project is not found, and NuGet and most binary packages hold
//! no source, only the descriptions.
//!
//! To support another kind of project, add an entry to `places.toml`.

mod archives;
mod find_library;
mod patterns;
#[cfg(test)]
mod tests;
mod with_libraries;
mod zip;

pub use find_library::Libraries;
pub use with_libraries::WithLibraries;
