//! What every search service must do.

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{models::WireFailure, protocol::RunScope};

/// A service that searches the web.
///
/// Every implementation must:
/// - only translate: another service is tried by whoever asks;
/// - never put its key into a problem, because the model reads it.
///
/// Implementations: [`Tavily`](super::Tavily), [`Exa`](super::Exa) and [`ExaWithoutKey`](super::ExaWithoutKey).
#[async_trait]
pub trait SearchService: Send + Sync {
    /// Its name, for the model and the user.
    fn name(&self) -> &'static str;

    /// Searches. Finding nothing is no problem.
    async fn search(
        &self,
        query: &WebQuery,
        scope: &RunScope,
    ) -> Result<Vec<FoundPage>, SearchProblem>;
}

/// What to search for. These are the arguments of the tool.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WebQuery {
    /// What the wanted page says, in a few words or a sentence.
    pub query: String,
    /// Only pages that are at most this old. Leave it out unless age matters.
    pub newer_than: Option<MaximumAge>,
    /// Only pages of these sites, such as docs.rs.
    #[serde(default)]
    pub only_sites: Vec<String>,
}

/// How old a page may be.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaximumAge {
    /// One day.
    Day,
    /// One week.
    Week,
    /// One month.
    Month,
    /// One year.
    Year,
}

impl MaximumAge {
    /// Its name in English, which some services use as well.
    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    /// Its length in days.
    pub fn days(self) -> i64 {
        match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 31,
            Self::Year => 366,
        }
    }
}

/// A page that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundPage {
    /// Its title.
    pub title: String,
    /// Its address.
    pub url: String,
    /// The parts that fit the search.
    pub excerpt: String,
}

/// Why a service did not search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchProblem {
    /// The user gave no key for it.
    NoKey,
    /// The run was cancelled.
    Cancelled,
    /// Anything else, in words that follow the name of the service.
    Failed(String),
}

/// How much of a service's error the model reads, in letters.
const LONGEST_DETAIL: usize = 300;

impl From<WireFailure> for SearchProblem {
    fn from(failure: WireFailure) -> Self {
        Self::Failed(match failure {
            WireFailure::Cancelled => return Self::Cancelled,
            WireFailure::TimedOut => "did not answer in time".into(),
            WireFailure::Connection(why) => format!("cannot be reached: {why}"),
            WireFailure::Status { status, body, .. } => match status {
                401 | 403 => "did not accept the key".into(),
                // The last two are Tavily's own.
                402 | 432 | 433 => "has no searches left on this account".into(),
                429 => "was asked too often".into(),
                _ => {
                    let detail: String = body.chars().take(LONGEST_DETAIL).collect();
                    format!("answered with error {status}: {detail}")
                }
            },
        })
    }
}
