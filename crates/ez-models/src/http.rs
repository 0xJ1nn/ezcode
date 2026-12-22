//! The HTTP client every provider is called with.

use std::time::Duration;

use reqwest::redirect::Policy;

/// How long to wait for a provider to accept a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// A client that never follows a redirect, which would carry the key in the headers to another address.
pub(crate) fn client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(Policy::none())
        .build()
}
