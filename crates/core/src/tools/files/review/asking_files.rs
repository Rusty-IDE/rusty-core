//! Changes files only after the user agreed, when much would be lost.

use std::sync::Arc;

use async_trait::async_trait;

use super::losses::{risks, Replaced};
use crate::{
    protocol::{
        Action, Approval, ApprovalRequest, Approver, Fact, FileRisk, Reason, Risk, RunScope,
        WhyRisky, WorkspacePath,
    },
    tools::{
        ChangeRefused, Expected, FileChange, FileContent, FileError, Files, ListQuery, Listing,
        SearchQuery, SearchResult,
    },
};

/// The [`Files`] that tools get when changes are real. In virtual mode the user looks at everything afterwards, so it
/// is not used there.
pub struct AskingFiles {
    real: Arc<dyn Files>,
    approver: Arc<dyn Approver>,
}

impl AskingFiles {
    /// Asks this approver before changing these files.
    pub fn new(real: Arc<dyn Files>, approver: Arc<dyn Approver>) -> Self {
        Self { real, approver }
    }

    /// What needs the user's agreement. Leaves out a file that is not as expected: the change is refused anyway, so
    /// there is nothing to ask.
    async fn risks(&self, changes: &[FileChange]) -> Vec<FileRisk> {
        let mut replaced = Vec::new();
        for change in changes {
            let Expected::Version(version) = change.expected() else {
                continue;
            };
            match self.real.read(change.path()).await {
                Ok(now) if now.version == version => replaced.push(Replaced {
                    change,
                    before: now.text,
                }),
                Ok(_) | Err(_) => {}
            }
        }
        risks(&replaced, changes)
    }

    async fn ask(&self, risks: Vec<FileRisk>, scope: &RunScope) -> Result<(), ChangeRefused> {
        let request = ApprovalRequest {
            call: scope.call.clone(),
            action: Action::ChangeFiles(risks.clone()),
            risk: Risk::Destructive,
            // Each loss is another one, so one yes says nothing about the next.
            grant: None,
        };
        let approval = self.approver.approve(request, scope).await;
        if scope.cancel.is_cancelled() {
            return Err(refused(&risks, |_| FileError::Cancelled));
        }
        match approval {
            Approval::Once | Approval::ForSession => Ok(()),
            Approval::Refused(reason) => Err(refused(&risks, |why| {
                FileError::NotAllowed(explain(why, reason.as_ref()))
            })),
        }
    }
}

#[async_trait]
impl Files for AskingFiles {
    async fn read(&self, path: &WorkspacePath) -> Result<FileContent, FileError> {
        self.real.read(path).await
    }

    /// The real files check the version again, so what the user agreed to is what is replaced.
    async fn change(
        &self,
        changes: &[FileChange],
        scope: &RunScope,
    ) -> Result<Vec<Fact>, ChangeRefused> {
        let risks = self.risks(changes).await;
        if !risks.is_empty() {
            self.ask(risks, scope).await?;
        }
        self.real.change(changes, scope).await
    }

    async fn list(&self, query: &ListQuery, scope: &RunScope) -> Result<Listing, FileError> {
        self.real.list(query, scope).await
    }

    async fn search(
        &self,
        query: &SearchQuery,
        scope: &RunScope,
    ) -> Result<SearchResult, FileError> {
        self.real.search(query, scope).await
    }
}

fn refused(risks: &[FileRisk], error: impl Fn(&WhyRisky) -> FileError) -> ChangeRefused {
    let problems = risks.iter();
    ChangeRefused {
        problems: problems
            .map(|risk| (risk.path.clone(), error(&risk.why)))
            .collect(),
    }
}

/// What the model is told.
fn explain(why: &WhyRisky, reason: Option<&Reason>) -> String {
    let why = match why {
        WhyRisky::MostIsLost { lost, of, .. } => format!("{lost} of its {of} lines would be lost"),
        WhyRisky::HoldsSecrets => "it holds secrets, and Git may have no copy".into(),
    };
    match reason {
        Some(Reason(reason)) => format!("{why}. The reason given: {reason}"),
        None => why,
    }
}
