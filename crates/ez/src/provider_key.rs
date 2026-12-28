//! The key of a provider: where it comes from, and where it may go.

use std::fmt;

use anyhow::{Result, anyhow, bail};
use ez_core::secrets::KeychainStore;
use ez_models::{is_here, is_local_url, local_address};
use ez_protocol::ApiFormat;
use ez_tools::Environment;
use tokio::sync::oneshot;

use crate::providers::Configured;
use crate::saved_keys::saved_keys;

/// There is no key for a provider that needs one.
#[derive(Debug)]
pub(crate) struct NoKey {
    pub(crate) provider: String,
    /// The variable its key is read from.
    pub(crate) variable: Option<String>,
}

impl fmt::Display for NoKey {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "No API key for `{}`. Add one with /login", self.provider)?;
        match &self.variable {
            Some(variable) => write!(out, ", or export {variable}."),
            None => out.write_str("."),
        }
    }
}

impl std::error::Error for NoKey {}

/// The variable to read a provider's key from: the user's own choice, else the list's when that is set and the
/// provider's standard variables are not.
pub(crate) fn key_variable_with(
    provider: &str,
    own: Option<&str>,
    listed: Option<&str>,
    env: &Environment,
) -> Option<String> {
    if let Some(name) = own {
        return Some(name.to_owned());
    }
    if KeychainStore::key_in_env(provider, |name| env.get(name)).is_some() {
        return None;
    }
    let set = |name: &&str| env.get(name).is_some_and(|key| !key.trim().is_empty());
    listed.filter(set).map(str::to_owned)
}

/// The key of a provider, where `listed` is the variable its catalog entry names.
pub(crate) async fn find_key_with(
    provider: &str,
    configured: &Configured,
    listed: Option<&str>,
    env: &Environment,
) -> Option<String> {
    let key_env = key_variable_with(provider, configured.key_env(provider), listed, env);
    let address = configured.address(provider).or_else(|| local_address(provider));
    let seldom_has_key = key_env.is_none() && address.is_some_and(is_here);
    let (provider, env) = (provider.to_owned(), env.clone());
    let (answer, asked) = oneshot::channel();
    // A thread of its own: a runtime waits for its blocking tasks when it ends, and nobody waits for this.
    std::thread::spawn(move || {
        // A server nearby seldom takes a key, so the keychain stays closed unless ez has put one there.
        let key = if seldom_has_key && !saved_keys().contains(&provider) {
            KeychainStore::key_in_env(&provider, |name| env.get(name))
        } else {
            KeychainStore.resolve_provider_key_with(&provider, key_env.as_deref(), |name| env.get(name))
        };
        answer.send(key)
    });
    asked.await.ok().flatten()
}

/// The key to send to this address, empty for a server that needs none.
pub(crate) fn required_key(provider: &str, format: ApiFormat, address: &str, key: Option<String>) -> Result<String> {
    let key = key.filter(|key| !key.trim().is_empty());
    let needs_key = if format == ApiFormat::Bedrock && address.is_empty() {
        if let Some(key) = key {
            return Ok(key);
        }
        true
    } else {
        let url = reqwest::Url::parse(address).map_err(|_| anyhow!("the address of {provider} is not a valid URL"))?;
        let local = is_local_url(&url);
        if let Some(key) = key {
            if url.scheme() == "http" && !local {
                // Only the host: an address can hold a password.
                let host = url.host_str().unwrap_or_default();
                bail!("refusing to send the {provider} key over plain http to {host}; use https or a local address");
            }
            return Ok(key);
        }
        !local
    };
    if needs_key {
        return Err(NoKey {
            provider: provider.to_owned(),
            variable: KeychainStore::env_var_for(provider),
        }
        .into());
    }
    Ok(String::new())
}

/// Whether a key may go to this address: never over plain http to another host.
pub(crate) fn key_allowed(address: &str) -> bool {
    reqwest::Url::parse(address).is_ok_and(|url| url.scheme() != "http" || is_local_url(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_never_goes_over_plain_http_to_another_host() {
        let key = Some("secret".to_owned());
        let refused = required_key("acme", ApiFormat::Chat, "http://models.example/v1", key);
        let said = refused.err().map(|error| error.to_string()).unwrap_or_default();
        assert!(said.contains("plain http") && said.contains("models.example"), "{said}");
    }

    #[test]
    fn a_configured_variable_wins_over_the_list_and_standard_names() {
        let env = |pairs: &[(&str, &str)]| {
            Environment::from(
                pairs
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                    .collect::<Vec<_>>(),
            )
        };
        let own = env(&[("MY_KEY", "mine"), ("TOGETHER_API_KEY", "standard")]);
        assert_eq!(
            key_variable_with("togetherai", Some("MY_KEY"), Some("LISTED_API_KEY"), &own).as_deref(),
            Some("MY_KEY")
        );
        let standard = env(&[("TOGETHER_API_KEY", "standard")]);
        assert_eq!(
            key_variable_with("togetherai", None, Some("LISTED_API_KEY"), &standard),
            None
        );
        let listed = env(&[("ACME_KEY", "listed")]);
        assert_eq!(
            key_variable_with("acme", None, Some("ACME_KEY"), &listed).as_deref(),
            Some("ACME_KEY")
        );
        assert_eq!(
            key_variable_with("acme", None, Some("ACME_KEY"), &Environment::default()),
            None
        );
    }
}
