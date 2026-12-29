//! Gets a page from the web, and only from there.

use std::{
    error::Error,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    header::CONTENT_TYPE,
    redirect::{Attempt, Policy},
    Client, Response, Url,
};

/// How long a page may take.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// How much of a page is read, in bytes. The server can say anything about its size, so what arrives is counted.
const MOST_BYTES: usize = 2 * 1024 * 1024;

/// How often a page may send us to another address.
const MOST_REDIRECTS: usize = 5;

/// Some sites refuse a program that does not say what it is.
const WHO_ASKS: &str = "Mozilla/5.0 (compatible; coding-agent)";

/// Whether an address may be reached.
type Rule = fn(IpAddr) -> bool;

/// Gets pages.
///
/// The address is checked where the connection is made, so a name cannot point to another computer between the check and
/// the connection. That holds for every address a page sends us to as well.
pub struct PageReader {
    client: Client,
    may_reach: Rule,
}

/// What a server sent.
pub struct Page {
    /// Where it was found in the end.
    pub address: String,
    /// What kind of data it is, such as `text/html`, as the server says.
    pub kind: String,
    pub body: Vec<u8>,
    /// Whether there was more.
    pub was_cut: bool,
}

impl PageReader {
    /// Fails when the system has no working encryption.
    pub fn new(may_reach: Rule) -> Result<Self, String> {
        let client = Client::builder()
            .user_agent(WHO_ASKS)
            .timeout(LONGEST_WAIT)
            .redirect(Policy::custom(move |next| follow(next, may_reach)))
            .dns_resolver(Arc::new(Names { may_reach }));
        let client = client.build().map_err(|error| cause(&error))?;
        Ok(Self { client, may_reach })
    }

    /// The page, or why there is none.
    pub async fn read(&self, address: &str) -> Result<Page, String> {
        let address =
            Url::parse(address).map_err(|error| format!("this is no address: {error}"))?;
        check(&address, self.may_reach)?;
        let answer = self.client.get(address).send().await;
        let answer = answer.map_err(|error| cause(&error))?;
        if !answer.status().is_success() {
            return Err(format!("the site answered {}", answer.status()));
        }
        receive(answer).await
    }
}

async fn receive(mut answer: Response) -> Result<Page, String> {
    let kind = answer.headers().get(CONTENT_TYPE);
    let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    let mut page = Page {
        address: answer.url().to_string(),
        kind: kind.to_lowercase(),
        body: Vec::new(),
        was_cut: false,
    };
    while let Some(piece) = answer.chunk().await.map_err(|error| cause(&error))? {
        let room = MOST_BYTES - page.body.len();
        page.body.extend(piece.iter().take(room));
        if piece.len() > room {
            page.was_cut = true;
            break;
        }
    }
    Ok(page)
}

fn follow(next: Attempt<'_>, may_reach: Rule) -> reqwest::redirect::Action {
    if next.previous().len() > MOST_REDIRECTS {
        return next.error("it sends us from one address to the next without end");
    }
    match check(next.url(), may_reach) {
        Ok(()) => next.follow(),
        Err(problem) => next.error(problem),
    }
}

/// Checks what can be seen in an address. One with a name is checked in [`Names`], when its number is known.
fn check(address: &Url, may_reach: Rule) -> Result<(), String> {
    if !["http", "https"].contains(&address.scheme()) {
        return Err("only addresses with http or https can be read".into());
    }
    let host = address.host_str().unwrap_or_default();
    let number = host.trim_matches(['[', ']']).parse::<IpAddr>();
    match number {
        Ok(number) if !may_reach(number) => Err(is_local(host)),
        Ok(_) | Err(_) => Ok(()),
    }
}

/// Finds the numbers of a name, and gives only those that may be reached.
struct Names {
    may_reach: Rule,
}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let may_reach = self.may_reach;
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let found: Vec<SocketAddr> = found.filter(|found| may_reach(found.ip())).collect();
            if found.is_empty() {
                return Err(is_local(name.as_str()).into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

fn is_local(host: &str) -> String {
    format!("{host} is on this computer or in the local network, and only public pages can be read")
}

/// The reason at the bottom of an error. The ones above it only say that something failed.
fn cause(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        return "the site did not answer in time".into();
    }
    let mut deepest: &dyn Error = error;
    while let Some(deeper) = deepest.source() {
        deepest = deeper;
    }
    deepest.to_string()
}
