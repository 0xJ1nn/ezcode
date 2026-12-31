//! Chunked OAuth token storage in the OS keychain (safe under Windows Credential Manager's 2560-byte limit).

use serde::{Deserialize, Serialize};

use crate::secrets::{SecretError, SecretStore};

/// Maximum UTF-8 bytes stored in a single keychain entry so Windows Credential Manager never truncates.
const CHUNK_BYTES: usize = 1_800;
/// Refresh skew in seconds before a token's expiry timestamp.
const REFRESH_SKEW_SECS: u64 = 60;

/// Stored OAuth credentials for one model provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthTokens {
    /// Short-lived bearer access token sent to the provider.
    pub access_token: String,
    /// Optional refresh token used to mint a fresh access token before expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Unix timestamp (seconds) when `access_token` expires, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    /// Provider-specific account identifier (for example `ChatGPT-Account-Id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// OAuth client identifier used when obtaining this token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
}

impl OAuthTokens {
    /// Returns true when the token has an expiry and is within 60 seconds of expiring.
    pub fn is_expiring(&self, now_epoch_secs: u64) -> bool {
        self.expires_at
            .is_some_and(|exp| now_epoch_secs.saturating_add(REFRESH_SKEW_SECS) >= exp)
    }
}

/// Loads saved OAuth tokens for `provider`, returning `None` when not signed in.
pub fn load_oauth_tokens(store: &dyn SecretStore, provider: &str) -> Result<Option<OAuthTokens>, SecretError> {
    let prefix = account_prefix(provider);
    let Some(count_raw) = store.get(&format!("{prefix}:n"))? else {
        return Ok(None);
    };
    let count: usize = count_raw.trim().parse().map_err(|_| SecretError::Backend {
        account: prefix.clone(),
        message: "saved sign-in metadata is corrupt".to_owned(),
    })?;
    if count == 0 {
        return Ok(None);
    }
    let mut joined = String::new();
    for idx in 0..count {
        let Some(chunk) = store.get(&format!("{prefix}:{idx}"))? else {
            return Ok(None);
        };
        joined.push_str(&chunk);
    }
    serde_json::from_str(&joined)
        .map(Some)
        .map_err(|error| SecretError::Backend {
            account: prefix,
            message: format!("saved sign-in cannot be read: {error}"),
        })
}

/// Saves OAuth tokens for `provider`, splitting across chunks so every OS keychain accepts them.
pub fn save_oauth_tokens(store: &dyn SecretStore, provider: &str, tokens: &OAuthTokens) -> Result<(), SecretError> {
    let prefix = account_prefix(provider);
    let json = serde_json::to_string(tokens).map_err(|error| SecretError::Backend {
        account: prefix.clone(),
        message: error.to_string(),
    })?;
    let previous = existing_count(store, &prefix);
    let chunks = split_utf8(&json, CHUNK_BYTES);
    for (idx, chunk) in chunks.iter().enumerate() {
        store.set(&format!("{prefix}:{idx}"), chunk)?;
    }
    store.set(&format!("{prefix}:n"), &chunks.len().to_string())?;
    for extra in chunks.len()..previous {
        let _ = store.delete(&format!("{prefix}:{extra}"));
    }
    Ok(())
}

/// Deletes all saved OAuth token chunks for `provider`.
pub fn delete_oauth_tokens(store: &dyn SecretStore, provider: &str) -> Result<(), SecretError> {
    let prefix = account_prefix(provider);
    let count = existing_count(store, &prefix);
    store.delete(&format!("{prefix}:n"))?;
    for idx in 0..count {
        store.delete(&format!("{prefix}:{idx}"))?;
    }
    Ok(())
}

fn account_prefix(provider: &str) -> String {
    let canonical = if provider == "openai-responses" {
        "openai"
    } else {
        provider
    };
    format!("oauth:{canonical}")
}

fn existing_count(store: &dyn SecretStore, prefix: &str) -> usize {
    store
        .get(&format!("{prefix}:n"))
        .ok()
        .flatten()
        .and_then(|raw| raw.trim().parse().ok())
        .unwrap_or(0)
}

/// Splits UTF-8 text into chunks each at most `max_bytes` bytes on valid char boundaries.
fn split_utf8(text: &str, max_bytes: usize) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + max_bytes).min(text.len());
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        chunks.push(&text[start..end]);
        start = end;
    }
    if chunks.is_empty() {
        chunks.push("");
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::{OAuthTokens, delete_oauth_tokens, load_oauth_tokens, save_oauth_tokens};
    use crate::secrets::{MemoryStore, SecretError};

    #[test]
    fn round_trips_multi_chunk_tokens_and_cleans_up_on_delete() -> Result<(), SecretError> {
        let store = MemoryStore::default();
        let big = OAuthTokens {
            access_token: "a".repeat(4_500),
            refresh_token: Some("r".repeat(1_200)),
            expires_at: Some(2_000_000_000),
            account_id: Some("acct_123".to_owned()),
            client_id: Some("app_demo".to_owned()),
        };
        save_oauth_tokens(&store, "openai", &big)?;
        assert_eq!(load_oauth_tokens(&store, "openai-responses")?, Some(big.clone()));
        assert!(!big.is_expiring(1_999_999_000));
        assert!(big.is_expiring(1_999_999_950));

        // Overwriting with a shorter token removes trailing chunks.
        let small = OAuthTokens {
            access_token: "short".to_owned(),
            refresh_token: None,
            expires_at: None,
            account_id: None,
            client_id: None,
        };
        save_oauth_tokens(&store, "openai", &small)?;
        assert_eq!(load_oauth_tokens(&store, "openai")?, Some(small));

        delete_oauth_tokens(&store, "openai")?;
        assert_eq!(load_oauth_tokens(&store, "openai")?, None);
        Ok(())
    }
}
