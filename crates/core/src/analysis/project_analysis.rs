//! What an app must be able to answer about a project.

use async_trait::async_trait;

use crate::{protocol::WorkspacePath, tools::ChangedFile};

/// Answers questions about the project of one workspace, in text for the model.
///
/// Every implementation must:
/// - write paths relative to the workspace, so that the model can give them to other tools;
/// - begin with what matters most, because a long answer is cut at the end;
/// - say about each path when it does not know it, and still answer for the others;
/// - bear that it is dropped before it is finished, when the run is cancelled.
#[async_trait]
pub trait ProjectAnalysis: Send + Sync {
    /// What these files and folders are, how they are connected, and what is risky about them. Without paths: the whole
    /// project.
    async fn context(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem>;

    /// What a change of these files and folders can break, and which tests to run. There is at least one. With names of
    /// functions, types or fields in them: also where these are used.
    async fn blast_radius(
        &self,
        paths: &[WorkspacePath],
        names: &[String],
    ) -> Result<String, AnalysisProblem>;

    /// How the infrastructure in these folders is put together, such as the modules of Terraform and who uses them. Without
    /// paths: the whole project.
    async fn infrastructure(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem>;

    /// How good the code of these files is now, and how good it was before. Without paths: what to improve first in the
    /// whole project.
    async fn health(&self, paths: &[WorkspacePath]) -> Result<String, AnalysisProblem>;

    /// Whether all code in these files and folders has at least this score, from 1 to 10. Without paths: the whole project.
    /// It says how many files were counted, which are below, the average, and what was left out.
    async fn reached(&self, paths: &[WorkspacePath], score: f64)
        -> Result<String, AnalysisProblem>;

    /// What a change made worse in these files, and which rules of the project it breaks. `None` when nothing. Problems that
    /// were there before do not count. Both texts of a file are given, because a draft is not on the disk.
    async fn made_worse(&self, changed: &[ChangedFile]) -> Result<Option<String>, AnalysisProblem>;
}

/// Why there is no answer, in words that follow a colon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisProblem(pub String);
