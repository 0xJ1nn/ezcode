//! What to tell the user when a provider refuses a request, in the provider's own words.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Response;
use serde_json::Value;
use tokio::time::timeout;

/// Enough for any reason; the rest of a long page is not one.
const MOST_BYTES: usize = 64 * 1024;
/// How long a provider may take to say why it refused a request.
const WAIT: Duration = Duration::from_secs(30);
/// The longest a provider's Retry-After may ask the session to wait.
const MOST_RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
const MOST_LETTERS: usize = 300;

/// A request the provider did not take.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// What happened and why.
    pub message: String,
    /// Whether the same request may work in a moment.
    pub retryable: bool,
    /// How long the provider asked to wait before another try, when it said.
    pub retry_after: Option<Duration>,
}

/// Reads why a response is not a reply. `None` when it is one.
pub(crate) async fn refusal(provider: &str, key: &str, response: &mut Response) -> Option<Refusal> {
    let status = response.status();
    if status.is_success() {
        return None;
    }
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(retry_after_wait);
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
    Some(explain(
        provider,
        key,
        status.as_u16(),
        &String::from_utf8_lossy(&body),
        retry_after,
    ))
}

fn explain(provider: &str, key: &str, status: u16, body: &str, retry_after: Option<Duration>) -> Refusal {
    let reason = reason(body);
    // An empty account or spent plan answers 429 too, and stays empty.
    let words = reason.as_deref().unwrap_or_default().to_lowercase();
    let permanent = [
        "quota",
        "billing",
        "credit",
        "balance",
        "out of money",
        "usage limit",
        "subscription",
    ]
    .iter()
    .any(|word| words.contains(word))
        || words
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|word| word == "plan");
    let plan_or_quota = status == 402 || (permanent && matches!(status, 403 | 429));
    let mut message = if status == 401 {
        format!("the {provider} key was refused (HTTP 401); check the key")
    } else if plan_or_quota {
        format!("{provider} reached a plan or quota limit (HTTP {status})")
    } else if status == 403 {
        format!("the {provider} key was refused (HTTP 403); check the key")
    } else if status == 429 {
        format!("{provider} is rate limiting requests (HTTP 429)")
    } else {
        format!("{provider} failed or refused the request (HTTP {status})")
    };
    if let Some(reason) = &reason {
        // Some providers repeat the key they were given.
        let reason = without_key(reason, key);
        message.push_str(": ");
        message.push_str(&reason);
    }
    let retryable = matches!(status, 408 | 429 | 500..=599) && !permanent;
    Refusal {
        message,
        retryable,
        retry_after: retryable.then_some(retry_after).flatten(),
    }
}

/// Reads a Retry-After header: seconds, or an HTTP-date the provider names.
fn retry_after_wait(value: &str) -> Option<Duration> {
    retry_after_at(value, SystemTime::now())
}

fn retry_after_at(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        // A header too large for u64 still means "a very long time".
        let seconds = value.parse::<u64>().unwrap_or(u64::MAX);
        return Some(Duration::from_secs(seconds).min(MOST_RETRY_AFTER));
    }
    let at = parse_http_date(value)?;
    let now = i64::try_from(now.duration_since(UNIX_EPOCH).ok()?.as_secs()).unwrap_or(i64::MAX);
    let wait = u64::try_from(at.saturating_sub(now).max(0)).unwrap_or(0);
    Some(Duration::from_secs(wait).min(MOST_RETRY_AFTER))
}

/// Reads an IMF-fixdate such as `Sun, 06 Nov 1994 08:49:37 GMT` as seconds since 1970.
fn parse_http_date(value: &str) -> Option<i64> {
    let mut parts = value.split_whitespace();
    if !parts.next()?.ends_with(',') {
        return None;
    }
    let day: u32 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':');
    let hour: u32 = clock.next()?.parse().ok()?;
    let minute: u32 = clock.next()?.parse().ok()?;
    let second: u32 = clock.next()?.parse().ok()?;
    if clock.next().is_some() || parts.next()? != "GMT" || parts.next().is_some() {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        _ => 28,
    };
    if hour > 23 || minute > 59 || second > 60 || !(1..=days_in_month).contains(&day) {
        return None;
    }
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = i64::from(month);
    let day_of_year = (153 * (adjusted_month + if adjusted_month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second))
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
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::{MOST_RETRY_AFTER, Refusal, explain, parse_http_date, retry_after_at};

    fn said(status: u16, body: &str) -> Refusal {
        explain("openai", "sk-secret", status, body, None)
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
            None,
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
            None,
        );
        assert!(!brief.message.contains("890"), "{}", brief.message);
        let named = explain(
            "openrouter",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Bad request: key=demo-key...(redacted)"}}"#,
            None,
        );
        assert!(!named.message.contains("demo-key"), "{}", named.message);
        let one_star = explain(
            "openai",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: demo-key*7890."}}"#,
            None,
        );
        assert!(!one_star.message.contains("7890"), "{}", one_star.message);
        let starred = explain(
            "openai",
            "demo-key-1234567890",
            401,
            r#"{"error":{"message":"Incorrect API key provided: demo-key*******7890."}}"#,
            None,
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
        let unpaid = said(402, r#"{"error":{"message":"This request requires more credits"}}"#);
        assert!(!unpaid.retryable && unpaid.message.contains("plan or quota limit (HTTP 402)"));
        let forbidden = said(403, r#"{"error":{"message":"subscription limit reached"}}"#);
        assert!(!forbidden.retryable && forbidden.message.contains("plan or quota limit (HTTP 403)"));
        let key = said(403, r#"{"error":{"message":"invalid api key"}}"#);
        assert!(!key.retryable && key.message.contains("key was refused (HTTP 403)"));
    }

    #[test]
    fn a_permanent_limit_is_not_worth_another_try() {
        for body in [
            r#"{"error":{"message":"Free usage limit reached. Try again next month."}}"#,
            r#"{"error":{"message":"usage limit reached"}}"#,
            r#"{"error":{"message":"plan limit reached"}}"#,
            r#"{"error":{"message":"Your subscription limit is used up"}}"#,
            r#"{"error":{"message":"quota exceeded"}}"#,
            r#"{"error":{"message":"billing problem"}}"#,
            r#"{"error":{"message":"out of credits"}}"#,
            r#"{"error":{"message":"balance is zero"}}"#,
            r#"{"error":{"message":"out of money"}}"#,
        ] {
            let refusal = said(429, body);
            assert!(!refusal.retryable, "{body}");
            assert!(refusal.message.contains("plan or quota"), "{}", refusal.message);
        }
        let transient = said(429, r#"{"error":{"message":"slow down"}}"#);
        assert!(transient.retryable);
        assert!(transient.message.contains("rate limiting"));
        let server = said(503, r#"{"error":{"message":"try again soon"}}"#);
        assert!(server.retryable);
    }

    #[test]
    fn retry_after_reads_seconds_and_http_dates() {
        assert_eq!(retry_after_at("2", UNIX_EPOCH), Some(Duration::from_secs(2)));
        assert_eq!(retry_after_at(" 7 ", UNIX_EPOCH), Some(Duration::from_secs(7)));
        assert_eq!(retry_after_at("0", UNIX_EPOCH), Some(Duration::ZERO));
        assert_eq!(retry_after_at("999999", UNIX_EPOCH), Some(MOST_RETRY_AFTER));
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(784_111_777));
        let before = UNIX_EPOCH + Duration::from_secs(784_111_777 - 5);
        assert_eq!(
            retry_after_at("Sun, 06 Nov 1994 08:49:37 GMT", before),
            Some(Duration::from_secs(5))
        );
        assert_eq!(retry_after_at("Sun, 31 Feb 1994 08:49:37 GMT", before), None);
        assert_eq!(retry_after_at("garbage", UNIX_EPOCH), None);
        assert_eq!(retry_after_at("Sun, 06 Nov 1994 08:49:37 PST", UNIX_EPOCH), None);
        assert_eq!(
            retry_after_at("Sun, 06 Nov 1994 08:49:37 GMT", SystemTime::UNIX_EPOCH),
            Some(MOST_RETRY_AFTER)
        );
    }

    #[test]
    fn a_retry_hint_rides_along_only_with_another_try() {
        let hinted = explain(
            "openai",
            "sk-secret",
            429,
            r#"{"error":{"message":"slow down"}}"#,
            Some(Duration::from_secs(3)),
        );
        assert!(hinted.retryable);
        assert_eq!(hinted.retry_after, Some(Duration::from_secs(3)));
        let permanent = explain(
            "openai",
            "sk-secret",
            429,
            r#"{"error":{"message":"Free usage limit reached"}}"#,
            Some(Duration::from_secs(3)),
        );
        assert!(!permanent.retryable);
        assert_eq!(permanent.retry_after, None);
    }
}
