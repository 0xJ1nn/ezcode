//! What to tell the user when a provider refuses a request, in the provider's own words.

use std::time::Duration;

use reqwest::Response;
use serde_json::Value;
use tokio::time::timeout;

/// Enough for any reason; the rest of a long page is not one.
const MOST_BYTES: usize = 64 * 1024;
/// How long a provider may take to say why it refused a request.
const WAIT: Duration = Duration::from_secs(30);
const MOST_LETTERS: usize = 300;

/// A request the provider did not take.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// What happened and why.
    pub message: String,
    /// Whether the same request may work in a moment.
    pub retryable: bool,
}

/// Reads why a response is not a reply. `None` when it is one.
pub(crate) async fn refusal(provider: &str, key: &str, response: &mut Response) -> Option<Refusal> {
    let status = response.status();
    if status.is_success() {
        return None;
    }
    let mut body = Vec::new();
    let reading = async {
        while body.len() < MOST_BYTES
            && let Ok(Some(chunk)) = response.chunk().await
        {
            let room = MOST_BYTES - body.len();
            body.extend_from_slice(&chunk[..chunk.len().min(room)]);
        }
    };
    let _ = timeout(WAIT, reading).await;
    Some(explain(provider, key, status.as_u16(), &String::from_utf8_lossy(&body)))
}

fn explain(provider: &str, key: &str, status: u16, body: &str) -> Refusal {
    let mut message = match status {
        401 | 403 => format!("the {provider} key was refused (HTTP {status}); check the key"),
        429 => format!("{provider} is rate limiting requests (HTTP 429)"),
        _ => format!("{provider} failed or refused the request (HTTP {status})"),
    };
    let reason = reason(body);
    if let Some(reason) = &reason {
        // Some providers repeat the key they were given.
        let reason = without_key(reason, key);
        message.push_str(": ");
        message.push_str(&reason);
    }
    // An empty account answers 429 too, and stays empty.
    let words = reason.unwrap_or_default().to_lowercase();
    let out_of_money = ["quota", "billing", "credit", "balance"]
        .iter()
        .any(|word| words.contains(word));
    Refusal {
        message,
        retryable: matches!(status, 408 | 429 | 500..=599) && !out_of_money,
    }
}

/// Removes the key and the shortened forms some providers quote back (for example `sk-ab...12`).
fn without_key(reason: &str, key: &str) -> String {
    let key = key.trim();
    if key.is_empty() {
        return reason.to_owned();
    }
    reason
        .split_whitespace()
        .map(|word| {
            let short = ["...", "…", "*"].iter().any(|gap| word.contains(gap))
                && word
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
                    .any(|part| {
                        let end = part.len() >= 2 && (key.starts_with(part) || key.ends_with(part));
                        end || (part.len() >= 4 && key.contains(part))
                    });
            if word.contains(key) || short { "…" } else { word }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The reason in an error body: a JSON message where providers put one, or a short plain text.
fn reason(body: &str) -> Option<String> {
    let text = match serde_json::from_str::<Value>(body) {
        Ok(body) => {
            // Gemini wraps its error in a list.
            let body = body.get(0).cloned().unwrap_or(body);
            let places = ["/error/message", "/message", "/detail", "/error", "/Message"];
            let found = places.iter().find_map(|place| body.pointer(place)?.as_str());
            found?.to_owned()
        }
        Err(_) if body.trim_start().starts_with('<') => return None,
        Err(_) => body.to_owned(),
    };
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(MOST_LETTERS).collect();
    let short = if short.len() < line.len() {
        format!("{short}…")
    } else {
        short
    };
    (!short.is_empty()).then_some(short)
}

#[cfg(test)]
mod tests {
    use super::{Refusal, explain};

    fn said(status: u16, body: &str) -> Refusal {
        explain("openai", "sk-secret", status, body)
    }

    #[test]
    fn the_providers_own_reason_is_shown() {
        for body in [
            r#"{"error":{"message":"no such model"}}"#,
            r#"[{"error":{"message":"no such model"}}]"#,
            r#"{"message":"no such model"}"#,
            r#"{"error":"no such model"}"#,
            "no such\n model",
        ] {
            let refusal = said(404, body);
            assert_eq!(
                refusal.message, "openai failed or refused the request (HTTP 404): no such model",
                "{body}"
            );
            assert!(!refusal.retryable);
        }
        for body in ["", "<html>gateway</html>", "{}"] {
            assert_eq!(
                said(503, body).message,
                "openai failed or refused the request (HTTP 503)"
            );
        }
    }

    #[test]
    fn the_key_is_never_repeated() {
        let refusal = said(401, r#"{"error":{"message":"Incorrect API key provided: sk-secret."}}"#);
        assert!(!refusal.message.contains("sk-secret"), "{}", refusal.message);
        assert!(
            refusal
                .message
                .starts_with("the openai key was refused (HTTP 401); check the key")
        );
        assert!(!refusal.retryable);
        let shortened = explain(
            "openrouter",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: demo-key...7890."}}"#,
        );
        assert!(
            !shortened.message.contains("demo-key") && !shortened.message.contains("7890"),
            "{}",
            shortened.message
        );
        let brief = explain(
            "openrouter",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: de...890."}}"#,
        );
        assert!(!brief.message.contains("890"), "{}", brief.message);
        let named = explain(
            "openrouter",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Bad request: key=demo-key...(redacted)"}}"#,
        );
        assert!(!named.message.contains("demo-key"), "{}", named.message);
        let one_star = explain(
            "openai",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: demo-key*7890."}}"#,
        );
        assert!(!one_star.message.contains("7890"), "{}", one_star.message);
        let starred = explain(
            "openai",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: demo-key*******7890."}}"#,
        );
        assert!(
            !starred.message.contains("demo-key") && !starred.message.contains("7890"),
            "{}",
            starred.message
        );
    }

    #[test]
    fn a_busy_provider_is_worth_another_try_and_an_empty_account_is_not() {
        assert!(said(429, r#"{"error":{"message":"slow down"}}"#).retryable);
        assert!(said(503, "").retryable);
        assert!(!said(429, r#"{"error":{"message":"You exceeded your current quota"}}"#).retryable);
        assert!(!said(402, "").retryable);
    }
}
