//! Reads the descriptions: ours, and those saved in the workspace.

use std::sync::LazyLock;

use serde::Deserialize;

use super::technology::Technology;
use crate::{
    protocol::WorkspacePath,
    tools::{FileError, Files},
};

/// Where a workspace keeps its own descriptions.
pub const SAVED: &str = ".rusty/checks.toml";

/// The descriptions that come with the core.
///
/// The one of Cargo is not called `cargo.toml`: where upper and lower case are the same, Cargo takes it for a package.
const OURS: &[&str] = &[
    include_str!("technologies/npm.toml"),
    include_str!("technologies/deno.toml"),
    include_str!("technologies/rust.toml"),
    include_str!("technologies/maven.toml"),
    include_str!("technologies/gradle.toml"),
    include_str!("technologies/python.toml"),
    include_str!("technologies/go.toml"),
    include_str!("technologies/dotnet.toml"),
    include_str!("technologies/php.toml"),
    include_str!("technologies/ruby.toml"),
    include_str!("technologies/swift.toml"),
    include_str!("technologies/dart.toml"),
    include_str!("technologies/elixir.toml"),
    include_str!("technologies/cmake.toml"),
    include_str!("technologies/terraform.toml"),
    include_str!("technologies/helm.toml"),
    include_str!("technologies/make.toml"),
    include_str!("technologies/just.toml"),
    include_str!("technologies/taskfile.toml"),
];

#[expect(
    clippy::expect_used,
    reason = "the files are ours, and a test reads every one"
)]
static OUR_TECHNOLOGIES: LazyLock<Vec<Technology>> = LazyLock::new(|| {
    let read = |text: &&str| toml::from_str(text).expect("a description of ours is correct");
    OURS.iter().map(read).collect()
});

/// What a workspace saved.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    #[serde(default)]
    technology: Vec<Technology>,
}

/// All descriptions, in groups. For each check the first group that has it is used.
pub struct Known {
    groups: [Vec<Technology>; 3],
}

impl Known {
    /// Those of this workspace and ours. Fails when the saved ones cannot be read, because ignoring them would run
    /// other commands than the project wants.
    pub async fn read(files: &dyn Files) -> Result<Self, String> {
        let path = WorkspacePath::new(SAVED).map_err(|error| error.to_string())?;
        match files.read(&path).await {
            Ok(saved) => Self::with_saved(&saved.text),
            Err(FileError::NotFound) => Self::with_saved(""),
            Err(error) => Err(format!("{SAVED}: {error}.")),
        }
    }

    /// The descriptions in this text and ours.
    pub fn with_saved(text: &str) -> Result<Self, String> {
        let saved: Saved = toml::from_str(text)
            .map_err(|error| format!("{SAVED} is not correct. Correct it first: {error}"))?;
        let (gaps, usual) = OUR_TECHNOLOGIES
            .iter()
            .cloned()
            .partition(|technology| technology.only_fills_gaps);
        Ok(Self {
            groups: [saved.technology, usual, gaps],
        })
    }

    /// The groups, the most important first.
    pub fn groups(&self) -> &[Vec<Technology>] {
        &self.groups
    }

    /// Every file that shows a technology.
    pub fn found_by(&self) -> Vec<String> {
        let all = self.groups.iter().flatten();
        all.flat_map(|technology| technology.found_by.clone())
            .collect()
    }
}
