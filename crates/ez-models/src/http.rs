//! The HTTP client every provider is called with.

use std::error::Error as StdError;
use std::time::Duration;

use reqwest::redirect::Policy;

/// How long to wait for a provider to accept a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// A client that never follows a redirect, which would carry the key in the headers to another address.
pub(crate) fn client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent(crate::identity::user_agent())
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(Policy::none())
        .build()
}

/// Describes a failed request with its causes, without the address and its query.
pub(crate) fn describe(error: &reqwest::Error) -> String {
    let part = |error: &dyn StdError| {
        let text = error.to_string();
        match text.find(" for url (") {
            Some(at) => text[..at].to_owned(),
            None => text,
        }
    };
    let mut parts = vec![part(error)];
    let mut source = error.source();
    while let Some(cause) = source {
        parts.push(part(cause));
        source = cause.source();
    }
    parts.retain(|text| !text.is_empty());
    parts.dedup();
    parts.join(": ")
}
