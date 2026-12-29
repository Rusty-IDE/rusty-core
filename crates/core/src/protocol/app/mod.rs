//! What an app provides: answers of the user, and credentials.

mod approval;
mod host;

pub use approval::{Action, Approval, ApprovalRequest, Approver, FileRisk, Grant, WhyRisky};
pub use host::{
    Answer, AnswerOption, AnsweredBy, ApprovalAnswer, AskUser, CredentialError, Credentials, Host,
    Question, Secret,
};
