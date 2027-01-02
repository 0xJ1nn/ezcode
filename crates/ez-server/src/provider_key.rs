//! The key of a provider: where it comes from, and where it may go.

use ez_core::oauth_tokens::{OAuthTokens, load_oauth_tokens, save_oauth_tokens};
use ez_core::secrets::KeychainStore;
use ez_models::oauth::{OpenAiOAuth, epoch_now};
use ez_models::{KeyRoad, is_here, key_road, local_address};
use ez_protocol::{ApiFormat, AuthMode, Environment};
use tokio::sync::oneshot;

const OAUTH_PREFIX: &str = "ez-oauth:";

/// Packs an OAuth bearer token and optional account id for passing to `providers::connect`.
pub(crate) fn encode_oauth(account_id: Option<&str>, access_token: &str) -> String {
    format!("{OAUTH_PREFIX}{}:{access_token}", account_id.unwrap_or_default())
}

/// Unpacks an internal OAuth token string into `(account_id, access_token)`.
pub(crate) fn decode_oauth(raw: &str) -> Option<(Option<&str>, &str)> {
    let rest = raw.strip_prefix(OAUTH_PREFIX)?;
    let (acct, token) = rest.split_once(':')?;
    Some(((!acct.is_empty()).then_some(acct), token))
}

use crate::error::ConnectError;
use crate::providers::Configured;
use crate::saved_keys::saved_keys;

/// The variable to read a provider's key from: the user's own choice, else the list's when that is set and the
/// provider's standard variables are not.
pub fn key_variable_with(provider: &str, own: Option<&str>, listed: Option<&str>, env: &Environment) -> Option<String> {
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
pub async fn find_key_with(
    provider: &str,
    configured: &Configured,
    listed: Option<&str>,
    env: &Environment,
) -> Option<String> {
    let prefers_oauth = configured.auth_mode(provider) == Some(AuthMode::Oauth);
    if prefers_oauth && let Some(token) = find_oauth_token(provider, configured).await {
        return Some(token);
    }
    let key_env = key_variable_with(provider, configured.key_env(provider), listed, env);
    let address = configured.address(provider).or_else(|| local_address(provider));
    let seldom_has_key = key_env.is_none() && address.is_some_and(is_here);
    let (provider_owned, env) = (provider.to_owned(), env.clone());
    let (answer, asked) = oneshot::channel();
    // A thread of its own: a runtime waits for its blocking tasks when it ends, and nobody waits for this.
    std::thread::spawn(move || {
        // A server nearby seldom takes a key, so the keychain stays closed unless ez has put one there.
        let key = if seldom_has_key && !saved_keys().contains(&provider_owned) {
            KeychainStore::key_in_env(&provider_owned, |name| env.get(name))
        } else {
            KeychainStore.resolve_provider_key_with(&provider_owned, key_env.as_deref(), |name| env.get(name))
        };
        answer.send(key)
    });
    if let Some(key) = asked.await.ok().flatten() {
        return Some(key);
    }
    if !seldom_has_key && configured.auth_mode(provider) != Some(AuthMode::ApiKey) {
        return find_oauth_token(provider, configured).await;
    }
    None
}

async fn find_oauth_token(provider: &str, configured: &Configured) -> Option<String> {
    let name = provider.to_owned();
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(load_oauth_tokens(&KeychainStore, &name).ok().flatten());
    });
    let mut tokens = rx.await.ok().flatten()?;
    if tokens.is_expiring(epoch_now())
        && matches!(provider, "openai" | "openai-responses")
        && let Some(refresh) = tokens.refresh_token.clone()
    {
        let client_id = configured
            .oauth_client_id(provider)
            .map(str::to_owned)
            .or_else(|| tokens.client_id.clone());
        if let Ok(fresh) = OpenAiOAuth::with_client_id(client_id).refresh(&refresh).await {
            tokens = OAuthTokens {
                access_token: fresh.access_token,
                refresh_token: fresh.refresh_token,
                expires_at: fresh.expires_at,
                account_id: fresh.account_id.or(tokens.account_id),
                client_id: Some(fresh.client_id),
            };
            let save_name = provider.to_owned();
            let to_save = tokens.clone();
            std::thread::spawn(move || {
                let _ = save_oauth_tokens(&KeychainStore, &save_name, &to_save);
            });
        }
    }
    Some(encode_oauth(tokens.account_id.as_deref(), &tokens.access_token))
}

/// The key to send to this address, empty for a server that needs none.
pub(crate) fn required_key(
    provider: &str,
    format: ApiFormat,
    address: &str,
    key: Option<String>,
) -> Result<String, ConnectError> {
    let key = key.filter(|key| !key.trim().is_empty());
    let needs_key = if format == ApiFormat::Bedrock && address.is_empty() {
        if let Some(key) = key {
            return Ok(key);
        }
        true
    } else {
        let road = key_road(address).ok_or_else(|| ConnectError::BadAddress {
            provider: provider.to_owned(),
        })?;
        match (key, road) {
            (Some(_), KeyRoad::Open { host }) => {
                return Err(ConnectError::PlainHttp {
                    provider: provider.to_owned(),
                    host,
                });
            }
            (Some(key), KeyRoad::Near | KeyRoad::Encrypted) => return Ok(key),
            (None, road) => road != KeyRoad::Near,
        }
    };
    if needs_key {
        return Err(ConnectError::NoKey {
            provider: provider.to_owned(),
            variable: KeychainStore::env_var_for(provider),
        });
    }
    Ok(String::new())
}

/// Whether a key may go to this address: never over plain http to another host.
pub fn key_allowed(address: &str) -> bool {
    matches!(key_road(address), Some(KeyRoad::Near | KeyRoad::Encrypted))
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
