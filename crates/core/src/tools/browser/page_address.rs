//! Which pages can be opened.

use std::fmt;

use reqwest::Url;

/// The address of a page on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageAddress {
    url: Url,
    port: u16,
}

impl PageAddress {
    /// Takes a full address such as `http://localhost:3000/login`. The error is for the model.
    pub fn new(text: &str) -> Result<Self, String> {
        let url =
            Url::parse(text).map_err(|why| format!("{text} is no address of a page: {why}."))?;
        match local_port(&url) {
            Some(port) => Ok(Self { url, port }),
            None => Err(format!(
                "{text} is not on this computer. Only pages of http://localhost and https://localhost can be opened."
            )),
        }
    }

    /// The port of the app that has the page.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl fmt::Display for PageAddress {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.url.fmt(text)
    }
}

/// The port, if this is a page that a program on this computer has.
pub(super) fn local_port(url: &Url) -> Option<u16> {
    let is_page = matches!(url.scheme(), "http" | "https");
    let host = url.host_str()?;
    let address = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>();
    let is_local = match address {
        Ok(address) => address.to_canonical().is_loopback(),
        Err(_) => host == "localhost" || host.ends_with(".localhost"),
    };
    (is_page && is_local)
        .then(|| url.port_or_known_default())
        .flatten()
}
