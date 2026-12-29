//! What a case holds, in the form it has in `case.json`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::protocol::CaseStatus;

/// One investigation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Case {
    pub id: String,
    pub title: String,
    pub question: String,
    /// How far it is, for the app: `frame`, `hypothesize`, `trace` or `model`.
    pub phase: String,
    pub status: CaseStatus,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, rename = "hypotheses")]
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(
        default,
        rename = "conclusion",
        skip_serializing_if = "Option::is_none"
    )]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    /// What only the old core used. It is written back as it was.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// Something that is either true or not.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    /// `H1`, `H2` and so on.
    pub id: String,
    pub statement: String,
    #[serde(rename = "kind")]
    pub about: ClaimAbout,
    pub status: ClaimStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// It is about behaviour and was confirmed without running anything. The note says why.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub static_only: bool,
    pub updated_at: String,
}

/// What a claim is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaimAbout {
    /// How it is built. Reading can prove it.
    Structure,
    /// What it does when it runs. Only something that ran can prove it.
    Behaviour,
}

/// What is known about a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimStatus {
    Open,
    Confirmed,
    Refuted,
    /// It was left undecided.
    Dropped,
}

/// Something that was seen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    /// `E1`, `E2` and so on.
    pub id: String,
    pub kind: EvidenceKind,
    pub summary: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// The file with the whole output, from the folder of the case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_file: Option<String>,
    #[serde(default, rename = "hypotheses")]
    pub claims: Vec<String>,
    #[serde(rename = "stance")]
    pub shows: Shows,
    pub by: String,
    pub at: String,
}

/// How something was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// Source code was read.
    Code,
    /// A program file was looked at without running it.
    Binary,
    /// Documents, comments or the history were read.
    Doc,
    /// A command, a test or the program itself was run.
    Command,
    /// A log, or a list of calls, of something that ran.
    Trace,
    /// A debugger stopped it.
    Debugger,
    /// What it sent or wrote was recorded.
    Capture,
    /// Someone saw it happen, such as the user.
    Observation,
}

/// What evidence says about its claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Shows {
    /// They look true.
    Supports,
    /// They look wrong.
    Refutes,
    /// Neither. It is good to know.
    Context,
}

impl EvidenceKind {
    /// Whether something ran, and was not only read.
    pub fn ran(self) -> bool {
        match self {
            Self::Code | Self::Binary | Self::Doc => false,
            Self::Command | Self::Trace | Self::Debugger | Self::Capture | Self::Observation => {
                true
            }
        }
    }
}

impl Case {
    /// A case without claims.
    pub fn new(id: String, title: String, question: String, now: String) -> Self {
        // The app needs to know what is looked at.
        let target = json!({ "kind": "source", "description": "this project" });
        Self {
            id,
            title,
            question,
            phase: "frame".into(),
            status: CaseStatus::Open,
            created_at: now.clone(),
            updated_at: now,
            claims: Vec::new(),
            evidence: Vec::new(),
            answer: None,
            pause_reason: None,
            other: Map::from_iter([("target".to_owned(), target)]),
        }
    }

    /// The evidence that says this about a claim.
    pub fn evidence_for<'a>(
        &'a self,
        claim: &'a str,
        shows: Shows,
    ) -> impl Iterator<Item = &'a Evidence> {
        let fits = move |seen: &&Evidence| {
            seen.shows == shows && seen.claims.iter().any(|named| named == claim)
        };
        self.evidence.iter().filter(fits)
    }
}
