//! Asks a provider whether it takes a key, before anybody relies on it. No model is called, so it costs nothing.

use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response, StatusCode};

use crate::http::{client, describe};
use crate::providers::ApiFormat;

/// How long a provider has to answer.
const WAIT: Duration = Duration::from_secs(10);

/// What a provider says about a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCheck {
    /// It takes the key.
    Works,
    /// It does not, with this HTTP status.
    Refused(u16),
    /// It shows the same to anyone, so only a message can tell.
    Open,
    /// It could not be asked, for this reason.
    Unknown(String),
}

/// Asks the provider at `address` whether it takes this key.
pub async fn check_key(provider: &str, format: ApiFormat, address: &str, key: &str) -> KeyCheck {
    if format == ApiFormat::Bedrock {
        return KeyCheck::Open;
    }
    let client = match client() {
        Ok(client) => client,
        Err(error) => return KeyCheck::Unknown(describe(&error)),
    };
    let address = address.trim_end_matches('/');
    if provider == "openrouter" {
        // Its models are there for anyone, but it has a page about the key itself.
        let asked = with_key(client.get(format!("{address}/key")), format, key);
        return verdict(format, send(asked).await);
    }
    let with = verdict(
        format,
        send(with_key(models(&client, format, address), format, key)).await,
    );
    if with != KeyCheck::Works {
        return with;
    }
    let without = send(models(&client, format, address)).await;
    if without.is_ok_and(|reply| reply.status().is_success()) {
        return KeyCheck::Open;
    }
    with
}

fn models(client: &Client, format: ApiFormat, address: &str) -> RequestBuilder {
    match format {
        ApiFormat::Gemini => client.get(format!("{address}/v1beta/models")),
        ApiFormat::Anthropic => client
            .get(format!("{address}/models"))
            .header("anthropic-version", "2023-06-01"),
        ApiFormat::Chat | ApiFormat::Responses | ApiFormat::Mistral | ApiFormat::Bedrock => {
            client.get(format!("{address}/models"))
        }
    }
}

fn with_key(request: RequestBuilder, format: ApiFormat, key: &str) -> RequestBuilder {
    match format {
        ApiFormat::Gemini => request.header("x-goog-api-key", key),
        ApiFormat::Anthropic => request.header("x-api-key", key),
        ApiFormat::Chat | ApiFormat::Responses | ApiFormat::Mistral | ApiFormat::Bedrock => request.bearer_auth(key),
    }
}

async fn send(request: RequestBuilder) -> Result<Response, String> {
    request.timeout(WAIT).send().await.map_err(|error| describe(&error))
}

fn verdict(format: ApiFormat, reply: Result<Response, String>) -> KeyCheck {
    let status = match reply {
        Ok(reply) => reply.status(),
        Err(reason) => return KeyCheck::Unknown(reason),
    };
    match status {
        status if status.is_success() => KeyCheck::Works,
        StatusCode::UNAUTHORIZED => KeyCheck::Refused(status.as_u16()),
        // Gemini calls a key it does not know a bad request.
        StatusCode::BAD_REQUEST if format == ApiFormat::Gemini => KeyCheck::Refused(status.as_u16()),
        // A key may be good for messages and still not be let near the list.
        status => KeyCheck::Unknown(format!("it answered with HTTP {}", status.as_u16())),
    }
}
