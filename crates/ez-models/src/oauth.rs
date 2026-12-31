//! OAuth 2.0 PKCE sign-in and token refresh for model subscriptions (OpenAI ChatGPT and Google bearer).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::Value;

use crate::http;
use crate::oauth_crypto::{base64url_decode, base64url_encode, encode_form, percent_decode, random_bytes, sha256};

/// Default OpenAI OAuth authorization endpoint.
pub const OPENAI_AUTH_URL: &str = "https://auth.openai.com/oauth/authorize";
/// Default OpenAI OAuth token exchange and refresh endpoint.
pub const OPENAI_TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
/// Default public OAuth client id for local open-source tools using ChatGPT plans.
pub const OPENAI_DEFAULT_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
/// Responses endpoint used by ChatGPT subscription OAuth bearer tokens.
pub const CHATGPT_RESPONSES_URL: &str = "https://chatgpt.com/backend-api/codex";
/// Default loopback callback port used by OpenAI's registered local redirect URI.
pub const OPENAI_CALLBACK_PORT: u16 = 1455;
/// Timeout for OAuth token exchange and refresh HTTP requests.
const OAUTH_HTTP_WAIT: Duration = Duration::from_secs(30);

/// Generated PKCE verifier, S256 challenge, and CSRF state token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pkce {
    /// High-entropy secret verifier sent during token exchange.
    pub verifier: String,
    /// Base64url(SHA-256(verifier)) sent in the authorization URL.
    pub challenge: String,
    /// Opaque anti-CSRF state checked on the callback.
    pub state: String,
}

impl Pkce {
    /// Generates a fresh PKCE challenge and state from OS-seeded randomness.
    pub fn generate() -> Self {
        let verifier = base64url_encode(&random_bytes(32));
        let challenge = base64url_encode(&sha256(verifier.as_bytes()));
        let state = base64url_encode(&random_bytes(24));
        Self {
            verifier,
            challenge,
            state,
        }
    }
}

/// Tokens returned by an OAuth token exchange or refresh call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenBundle {
    /// Bearer access token.
    pub access_token: String,
    /// Refresh token when the server issued one.
    pub refresh_token: Option<String>,
    /// Unix epoch timestamp in seconds when `access_token` expires.
    pub expires_at: Option<u64>,
    /// Extracted account id (such as `chatgpt_account_id` from an OpenAI JWT).
    pub account_id: Option<String>,
    /// Client id that obtained this bundle.
    pub client_id: String,
}

#[derive(Deserialize)]
struct RawTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    id_token: Option<String>,
}

/// Configuration for OpenAI ChatGPT OAuth 2.0 + PKCE.
#[derive(Debug, Clone)]
pub struct OpenAiOAuth {
    /// OAuth client identifier.
    pub client_id: String,
    /// Authorization URL.
    pub auth_url: String,
    /// Token exchange and refresh URL.
    pub token_url: String,
}

impl Default for OpenAiOAuth {
    fn default() -> Self {
        Self {
            client_id: OPENAI_DEFAULT_CLIENT_ID.to_owned(),
            auth_url: OPENAI_AUTH_URL.to_owned(),
            token_url: OPENAI_TOKEN_URL.to_owned(),
        }
    }
}

impl OpenAiOAuth {
    /// Creates an OpenAI OAuth helper with an optional client id override.
    pub fn with_client_id(client_id: Option<String>) -> Self {
        let mut cfg = Self::default();
        if let Some(id) = client_id.filter(|id| !id.trim().is_empty()) {
            cfg.client_id = id;
        }
        cfg
    }

    /// Builds the browser authorization URL with PKCE S256 parameters.
    pub fn authorize_url(&self, redirect_uri: &str, pkce: &Pkce) -> String {
        let pairs = [
            ("response_type", "code"),
            ("client_id", self.client_id.as_str()),
            ("redirect_uri", redirect_uri),
            ("scope", "openid profile email offline_access"),
            ("code_challenge", pkce.challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", pkce.state.as_str()),
            ("id_token_add_organizations", "true"),
            ("codex_cli_simplified_flow", "true"),
        ];
        format!("{}?{}", self.auth_url, encode_form(&pairs))
    }

    /// Exchanges an authorization `code` for access and refresh tokens.
    pub async fn exchange_code(&self, code: &str, redirect_uri: &str, verifier: &str) -> Result<TokenBundle, String> {
        let body = encode_form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", &self.client_id),
            ("code_verifier", verifier),
        ]);
        self.post_token(body, None).await
    }

    /// Uses a saved `refresh_token` to obtain a fresh access token.
    pub async fn refresh(&self, refresh_token: &str) -> Result<TokenBundle, String> {
        let body = encode_form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", &self.client_id),
        ]);
        self.post_token(body, Some(refresh_token.to_owned())).await
    }

    async fn post_token(&self, body: String, fallback_refresh: Option<String>) -> Result<TokenBundle, String> {
        let client = http::client().map_err(|error| http::describe(&error))?;
        let response = client
            .post(&self.token_url)
            .timeout(OAUTH_HTTP_WAIT)
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|error| http::describe(&error))?;
        let status = response.status();
        let text = response.text().await.map_err(|error| http::describe(&error))?;
        if !status.is_success() {
            return Err(format!("sign-in token request failed with HTTP {}", status.as_u16()));
        }
        let parsed: RawTokenResponse =
            serde_json::from_str(&text).map_err(|error| format!("unreadable token response: {error}"))?;
        let expires_at = parsed.expires_in.map(|secs| epoch_now().saturating_add(secs));
        let account_id = extract_chatgpt_account_id(&parsed.access_token)
            .or_else(|| parsed.id_token.as_deref().and_then(extract_chatgpt_account_id));
        Ok(TokenBundle {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token.or(fallback_refresh),
            expires_at,
            account_id,
            client_id: self.client_id.clone(),
        })
    }
}

/// Parses a redirect URL or raw query string and verifies `expected_state`, returning the authorization code.
pub fn parse_callback(input: &str, expected_state: &str) -> Result<String, String> {
    let trimmed = input.trim();
    let query = trimmed
        .split_once('?')
        .map_or(trimmed, |(_, rest)| rest)
        .split('#')
        .next()
        .unwrap_or_default();
    let (mut code, mut state, mut error, mut desc) = (None, None, None, None);
    for pair in query.split('&').filter(|part| !part.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let decoded = percent_decode(value);
        match key {
            "code" => code = Some(decoded),
            "state" => state = Some(decoded),
            "error" => error = Some(decoded),
            "error_description" => desc = Some(decoded),
            _ => {}
        }
    }
    if let Some(err) = error {
        let detail = desc.map_or(err.clone(), |d| format!("{err}: {d}"));
        return Err(format!("sign-in was refused: {detail}"));
    }
    if state.as_deref() != Some(expected_state) {
        return Err("sign-in callback state does not match".to_owned());
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| "sign-in callback had no authorization code".to_owned())
}

/// Extracts `chatgpt_account_id` from an OpenAI OAuth JWT payload without verifying signatures.
pub fn extract_chatgpt_account_id(jwt: &str) -> Option<String> {
    let payload = jwt.split('.').nth(1)?;
    let bytes = base64url_decode(payload)?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("https://api.openai.com/auth")
        .and_then(|claim| claim.get("chatgpt_account_id"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// True when `token` is a Google OAuth2 bearer access token rather than an AI Studio API key.
pub fn is_google_bearer(token: &str) -> bool {
    let trimmed = token.trim();
    trimmed.starts_with("ya29.") || trimmed.starts_with("Bearer ") || trimmed.starts_with("bearer ")
}

/// Strips an optional `Bearer ` prefix from a bearer token.
pub fn strip_bearer(token: &str) -> &str {
    let trimmed = token.trim();
    trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .map_or(trimmed, str::trim)
}

/// Current Unix epoch time in seconds.
pub fn epoch_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::{extract_chatgpt_account_id, is_google_bearer, parse_callback, strip_bearer};
    use crate::oauth_crypto::{base64url_encode, sha256};

    #[test]
    fn pkce_s256_matches_rfc7636_test_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = base64url_encode(&sha256(verifier.as_bytes()));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn extracts_chatgpt_account_id_from_jwt() {
        let payload = r#"{"https://api.openai.com/auth":{"chatgpt_account_id":"acct_pro_42"}}"#;
        let jwt = format!("eyJhbGciOiJSUzI1NiJ9.{}.sig", base64url_encode(payload.as_bytes()));
        assert_eq!(extract_chatgpt_account_id(&jwt).as_deref(), Some("acct_pro_42"));
    }

    #[test]
    fn parses_callback_and_checks_state() {
        let ok = parse_callback("http://localhost:1455/auth/callback?code=abc123&state=s1", "s1");
        assert_eq!(ok.as_deref(), Ok("abc123"));
        assert!(parse_callback("http://localhost:1455/auth/callback?code=abc&state=wrong", "s1").is_err());
        assert!(parse_callback("http://localhost:1455/auth/callback?error=access_denied&state=s1", "s1").is_err());
    }

    #[test]
    fn detects_google_bearer_tokens() {
        assert!(is_google_bearer("ya29.a0AfH6SMB_example"));
        assert!(is_google_bearer("Bearer my-token"));
        assert!(!is_google_bearer("AIzaSyDemoKey"));
        assert_eq!(strip_bearer("Bearer tok123"), "tok123");
    }
}
