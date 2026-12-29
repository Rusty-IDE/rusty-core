//! Where GitHub answers.

use crate::protocol::{Detail, ModelError};

/// The addresses that belong to one GitHub.
pub struct Addresses {
    /// Where the user signs in, without `https://`.
    pub host: String,
    /// Gives new tokens.
    pub tokens: String,
    /// Knows the subscription.
    pub account: String,
    /// Has the models.
    pub models: String,
}

impl Addresses {
    /// The addresses for this host.
    pub fn of(host: &str) -> Result<Self, ModelError> {
        let host = host.trim_start_matches("https://").trim_end_matches('/');
        let (account, models) = if host == "github.com" {
            ("api.github.com".into(), "api.githubcopilot.com".into())
        } else if is_of_a_company(host) {
            (format!("api.{host}"), format!("copilot-api.{host}"))
        } else {
            let text = format!("{host} is not an address of GitHub");
            return Err(ModelError::BadRequest(Detail { text }));
        };
        Ok(Self {
            host: host.into(),
            tokens: format!("https://{host}/login/oauth/access_token"),
            account: format!("https://{account}"),
            models: format!("https://{models}"),
        })
    }
}

fn is_of_a_company(host: &str) -> bool {
    let allowed = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    let mut names = host
        .strip_suffix(".ghe.com")
        .into_iter()
        .flat_map(|company| company.split('.'))
        .peekable();
    names.peek().is_some() && names.all(|name| !name.is_empty() && name.chars().all(allowed))
}
