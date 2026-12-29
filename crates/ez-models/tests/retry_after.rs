//! How a provider's refusal says when to try again and whether trying can help.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;

use ez_models::{Message, OpenAiChat, Provider, Request};
use ez_protocol::{ErrorCause, Event, ModelId};
use futures_core::Stream;

fn request() -> Request {
    Request {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: "local".to_owned(),
            id: "x".to_owned(),
        },
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: Vec::new(),
        effort: ez_protocol::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

/// How a request ends when the server answers with this status.
fn failure(status: &str, headers: &str, body: &str) -> Option<Event> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let address = listener.local_addr().ok()?.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    asked(&address)
}

/// The error a request to this address ends with.
fn asked(address: &str) -> Option<Event> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        let provider = OpenAiChat::new("local", format!("http://{address}"), "").ok()?;
        let mut stream = Box::pin(provider.stream(request()));
        while let Some(event) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
            if matches!(event, Event::SessionError { .. }) {
                return Some(event);
            }
        }
        None
    })
}

fn refusal(headers: &str, body: &str) -> Option<(String, bool, Option<u64>)> {
    match failure("429 Too Many Requests", headers, body)? {
        Event::SessionError {
            message,
            retryable,
            retry_after_ms,
            ..
        } => Some((message, retryable, retry_after_ms)),
        _ => None,
    }
}

fn cause(event: Option<Event>) -> Option<ErrorCause> {
    match event? {
        Event::SessionError { cause, .. } => Some(cause),
        _ => None,
    }
}

#[test]
fn a_failure_says_what_stands_in_the_way() {
    let said = |status, body| cause(failure(status, "", body));
    assert_eq!(said("401 Unauthorized", ""), Some(ErrorCause::Key));
    assert_eq!(said("403 Forbidden", ""), Some(ErrorCause::Key));
    assert_eq!(said("403 Forbidden", "Your quota is used up"), Some(ErrorCause::Plan));
    assert_eq!(said("402 Payment Required", ""), Some(ErrorCause::Plan));
    assert_eq!(said("429 Too Many Requests", "slow down"), Some(ErrorCause::NoAnswer));
    assert_eq!(said("503 Service Unavailable", ""), Some(ErrorCause::NoAnswer));
    assert_eq!(said("404 Not Found", "no such model"), Some(ErrorCause::Other));
}

#[test]
fn a_server_that_is_gone_did_not_answer() {
    let address = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .map(|address| address.to_string());
    let gone = address.ok().and_then(|address| asked(&address));
    assert_eq!(cause(gone), Some(ErrorCause::NoAnswer));
}

#[test]
fn a_retry_after_header_in_seconds_reaches_the_session() {
    let hinted = refusal("Retry-After: 2\r\n", r#"{"error":{"message":"slow down"}}"#);
    assert_eq!(
        hinted,
        Some((
            "local is rate limiting requests (HTTP 429): slow down".to_owned(),
            true,
            Some(2_000),
        ))
    );
}

#[test]
fn a_retry_after_http_date_is_read_and_capped() {
    let hinted = refusal(
        "Retry-After: Sat, 31 Dec 9999 23:59:59 GMT\r\n",
        r#"{"error":{"message":"slow down"}}"#,
    );
    assert_eq!(
        hinted,
        Some((
            "local is rate limiting requests (HTTP 429): slow down".to_owned(),
            true,
            Some(300_000),
        ))
    );
}

#[test]
fn a_free_usage_limit_is_permanent_and_ignores_the_retry_hint() {
    let limited = refusal(
        "Retry-After: 30\r\n",
        r#"{"error":{"message":"Free usage limit reached. Try again next month."}}"#,
    );
    assert_eq!(
        limited,
        Some((
            "local reached a plan or quota limit (HTTP 429): Free usage limit reached. Try again next month."
                .to_owned(),
            false,
            None,
        ))
    );
}

#[test]
fn a_transient_limit_without_a_header_keeps_the_default_backoff() {
    let busy = refusal("", r#"{"error":{"message":"slow down"}}"#);
    assert_eq!(
        busy,
        Some((
            "local is rate limiting requests (HTTP 429): slow down".to_owned(),
            true,
            None,
        ))
    );
}
