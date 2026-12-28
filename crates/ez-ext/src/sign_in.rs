//! Signing in to an MCP server in the browser, and out again.

pub(crate) mod kept;
mod landing;
mod one_sign_in;

use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use reqwest::Url;
use rmcp::transport::auth::{AuthError, OAuthClientConfig, OAuthTokenResponse};
use rmcp::transport::{AuthorizationManager, OAuthAddressPolicy};
use thiserror::Error;

use crate::expand::expand_server;
use crate::ground::{Ground, ServerEntry};
use crate::launch::{ConnectError, validate_http_url};
use crate::tool::clean_description;
use kept::SignIns;
use landing::{Answer, Landing};
use one_sign_in::{Kept, OneSignIn};

/// How the servers name this program on their pages.
const CLIENT_NAME: &str = "ezCODE";
/// How long a server may take to end a key. It is deleted here before it is asked.
const REVOKE_WAIT: Duration = Duration::from_secs(30);
/// Google renews a key only when it is asked in words of its own.
const GOOGLE: &str = "accounts.google.com";

/// Why a sign-in did not work.
#[derive(Debug, Error)]
pub enum SignInError {
    /// It is started here.
    #[error("it is a program on this computer; only a server with an address has a sign-in")]
    NoAddress,
    /// Its address or settings are wrong.
    #[error(transparent)]
    Settings(#[from] ConnectError),
    /// The user gave it a key by hand, which goes first.
    #[error("its settings send an Authorization header, and ez uses that instead of a sign-in")]
    OwnKey,
    /// It says nothing about signing in.
    #[error("it offers no sign-in")]
    NotOffered,
    /// It knows only programs that were registered by hand.
    #[error("it takes only programs its owner has registered. Register one there and set `oauth.client_id` for it")]
    Unregistered,
    /// The port for the way back is taken.
    #[error("the browser cannot come back to this computer: {0}")]
    Port(std::io::Error),
    /// What was pasted is not the address the browser ended at.
    #[error("that is not the address the browser ended at")]
    WrongAddress,
    /// The user or the server said no.
    #[error("the sign-in was refused: {0}")]
    Refused(String),
    /// There is nothing to sign out of.
    #[error("you are not signed in to it")]
    NotSignedIn,
    /// Anything else, in the words of the library.
    #[error("{0}")]
    Failed(String),
}

impl From<AuthError> for SignInError {
    fn from(error: AuthError) -> Self {
        Self::Failed(clean_description(&error.to_string()))
    }
}

/// Whether the server was told that a key is not used any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// It has ended the key.
    Told,
    /// It has no way to be told, so the key ends by itself.
    NoWay,
    /// It could not be told.
    Failed(String),
}

/// A sign-in that waits for the user in the browser.
pub struct SignIn {
    manager: AuthorizationManager,
    kept: OneSignIn,
    landing: Landing,
    page: String,
    state: String,
}

impl Ground {
    /// Asks the server how to sign in, and gets the page for it ready.
    pub async fn sign_in(&self, entry: &ServerEntry) -> Result<SignIn, SignInError> {
        let address = self.address(entry)?;
        let server = expand_server(&entry.config, &self.env).map_err(ConnectError::from)?;
        if has_own_key(&server.headers) {
            return Err(SignInError::OwnKey);
        }
        let kept = OneSignIn::at(&self.sign_ins, &address);
        kept.try_keychain().await?;
        // The user named this server, and that of a company can have its sign-in inside the company's network.
        let mut manager = AuthorizationManager::new_allowing_private_addresses(address.as_str()).await?;
        manager.set_credential_store(kept.clone());
        let found = manager.resolve_metadata().await?;
        let (offered, registers) = (
            found.source.is_discovered(),
            found.metadata.registration_endpoint.is_some(),
        );
        manager.set_metadata(found.metadata);
        let settings = server.oauth;
        let landing = Landing::open(settings.callback_port).await.map_err(SignInError::Port)?;
        let scopes = if settings.scopes.is_empty() {
            manager.select_initial_scopes(&[]).await
        } else {
            settings.scopes
        };
        let scopes: Vec<&str> = scopes.iter().map(String::as_str).collect();
        let mut client = match settings.client_id {
            Some(id) => OAuthClientConfig::new(id, landing.address()),
            None if !registers => return Err(SignInError::Unregistered),
            None => match manager.register_client(CLIENT_NAME, &landing.address(), &scopes).await {
                Ok(client) => client,
                Err(_) if !offered => return Err(SignInError::NotOffered),
                Err(error) => return Err(error.into()),
            },
        };
        client.client_secret = settings.client_secret.or(client.client_secret);
        kept.set_client_secret(client.client_secret.clone());
        manager.configure_client(client)?;
        let (page, state) = checked_page(&manager.get_authorization_url(&scopes).await?)?;
        Ok(SignIn {
            manager,
            kept,
            landing,
            page,
            state,
        })
    }

    /// Deletes the sign-in from this computer, then asks the server to end it.
    pub async fn sign_out(&self, entry: &ServerEntry) -> Result<Ended, SignInError> {
        let address = self.address(entry)?;
        let kept = OneSignIn::at(&self.sign_ins, &address);
        let held = kept.read().await?.ok_or(SignInError::NotSignedIn)?;
        rmcp::transport::CredentialStore::clear(&kept).await?;
        Ok(end(&address, held).await.unwrap_or_else(Ended::Failed))
    }

    fn address(&self, entry: &ServerEntry) -> Result<String, SignInError> {
        let server = expand_server(&entry.config, &self.env).map_err(ConnectError::from)?;
        let address = server.url.ok_or(SignInError::NoAddress)?;
        validate_http_url(&address, true)?;
        Ok(address)
    }
}

impl SignIn {
    /// The page the user signs in on.
    pub fn page(&self) -> &str {
        &self.page
    }

    /// Waits until the browser comes back, or until `pasted` gives the address it ended at. Then gets the key and
    /// keeps it.
    pub async fn finish(self, pasted: impl Future<Output = Option<String>>) -> Result<(), SignInError> {
        let (answer, browser) = tokio::select! {
            (answer, browser) = self.landing.wait(&self.state) => (answer, Some(browser)),
            Some(text) = pasted => {
                let query = text.trim().split_once('?').map_or("", |(_, query)| query);
                let query = query.split('#').next().unwrap_or_default();
                (landing::answer_in(query, &self.state).ok_or(SignInError::WrongAddress)?, None)
            }
        };
        let done = self.take(answer).await;
        if let Some(browser) = browser {
            let text = match &done {
                Ok(()) => "You are signed in. You can close this page and go back to ez.".to_owned(),
                Err(error) => format!("You are not signed in: {error}"),
            };
            browser.show(&text).await;
        }
        done
    }

    async fn take(&self, answer: Answer) -> Result<(), SignInError> {
        match answer {
            Answer::Code { code, issuer } => {
                self.manager
                    .exchange_code_for_token_with_issuer(&code, &self.state, issuer.as_deref())
                    .await?;
                Ok(self.kept.note().await?)
            }
            Answer::Refused(why) => Err(SignInError::Refused(why)),
        }
    }
}

/// What renews the key for this address, when the user has signed in there.
pub(crate) async fn signed_in(all: &SignIns, address: &str) -> Result<Option<AuthorizationManager>, AuthError> {
    let kept = OneSignIn::at(all, address);
    let Some(held) = kept.read().await? else {
        return Ok(None);
    };
    let mut manager = AuthorizationManager::new_allowing_private_addresses(address).await?;
    manager.set_credential_store(kept);
    if !manager.initialize_from_store().await? {
        return Ok(None);
    }
    if held.client_secret.is_some() {
        let mut client = OAuthClientConfig::new(held.credentials.client_id, address);
        client.client_secret = held.client_secret;
        manager.configure_client(client)?;
    }
    Ok(Some(manager))
}

/// Whether the user gave the server a key by hand.
pub(crate) fn has_own_key(headers: &BTreeMap<String, String>) -> bool {
    headers.keys().any(|name| name.eq_ignore_ascii_case("authorization"))
}

/// The page as it is opened, and the mark its answer must carry. A server names the page, and a browser opens
/// more than web pages, so nothing else gets through.
fn checked_page(page: &str) -> Result<(String, String), SignInError> {
    validate_http_url(page, true)?;
    let mut page = Url::parse(page).map_err(|error| SignInError::Failed(error.to_string()))?;
    let state = page.query_pairs().find(|(name, _)| name == "state");
    let state = state.map(|(_, value)| value.into_owned()).unwrap_or_default();
    if page.host_str() == Some(GOOGLE) {
        page.query_pairs_mut()
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent");
    }
    Ok((page.into(), state))
}

/// Tells the server that gave out a key to end it. A key never goes to anybody else, also when the MCP server
/// names another one now.
async fn end(address: &str, held: Kept) -> Result<Ended, String> {
    let words = |error: AuthError| clean_description(&error.to_string());
    let manager = AuthorizationManager::new_allowing_private_addresses(address)
        .await
        .map_err(words)?;
    let metadata = manager.resolve_metadata().await.map_err(words)?.metadata;
    let issuer = metadata.issuer.as_ref().unwrap_or(&metadata.token_endpoint);
    if held.credentials.issuer.as_ref() != Some(issuer) {
        return Err("it uses another sign-in service now".to_owned());
    }
    let place = metadata.additional_fields.get("revocation_endpoint");
    let Some(place) = place.and_then(|place| place.as_str()) else {
        return Ok(Ended::NoWay);
    };
    validate_http_url(place, true).map_err(|error| error.to_string())?;
    let (server, place) = (Url::parse(address), Url::parse(place));
    let (Ok(server), Ok(place)) = (server, place) else {
        return Ok(Ended::NoWay);
    };
    if !OAuthAddressPolicy::new(&server)
        .allowing_private_addresses()
        .allows_url(&place)
    {
        return Err("its address for that is not allowed".to_owned());
    }
    let Some(token) = held.credentials.token_response.as_ref().map(longest_lived) else {
        return Ok(Ended::NoWay);
    };
    let client = reqwest::Client::builder()
        .timeout(REVOKE_WAIT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;
    let id = held.credentials.client_id;
    let form = form(&[("token", &token), ("client_id", &id)]);
    let mut request = client
        .post(place)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form);
    if let Some(secret) = &held.client_secret {
        request = request.basic_auth(&id, Some(secret));
    }
    let said = request.send().await.map_err(|error| error.without_url().to_string())?;
    if said.status().is_success() {
        Ok(Ended::Told)
    } else {
        Err(format!("it answered {}", said.status()))
    }
}

/// The key that makes new ones, or the only one there is.
fn longest_lived(answer: &OAuthTokenResponse) -> String {
    let words = serde_json::to_value(answer).unwrap_or_default();
    let word = |name: &str| words.get(name).and_then(|word| word.as_str()).map(str::to_owned);
    word("refresh_token")
        .or_else(|| word("access_token"))
        .unwrap_or_default()
}

fn form(fields: &[(&str, &str)]) -> String {
    let empty = Url::parse("http://localhost/");
    let Ok(mut address) = empty else {
        return String::new();
    };
    address.query_pairs_mut().extend_pairs(fields);
    address.query().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::checked_page;

    #[test]
    fn only_a_web_page_is_opened() -> Result<(), super::SignInError> {
        assert!(checked_page("file:///Applications/Calculator.app").is_err());
        assert!(checked_page("http://a.example/authorize?state=1").is_err());
        let (page, state) = checked_page("https://a.example/authorize?state=1")?;
        assert_eq!(
            (page.as_str(), state.as_str()),
            ("https://a.example/authorize?state=1", "1")
        );
        let (google, _) = checked_page("https://accounts.google.com/o/oauth2/v2/auth?state=1")?;
        assert!(google.contains("access_type=offline"), "{google}");
        Ok(())
    }
}
