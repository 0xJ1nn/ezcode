//! How a provider's refusal says when to try again and whether trying can help.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;

use ez_models::{Message, OpenAiChat, Provider, Request};
use ez_protocol::{Event, ModelId};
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

fn refusal(headers: &str, body: &str) -> Option<(String, bool, Option<u64>)> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let address = listener.local_addr().ok()?.to_string();
    let response = format!(
        "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        let provider = OpenAiChat::new("local", format!("http://{address}"), "").ok()?;
        let mut stream = Box::pin(provider.stream(request()));
        while let Some(event) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
            if let Event::SessionError {
                message,
                retryable,
                retry_after_ms,
                ..
            } = event
            {
                return Some((message, retryable, retry_after_ms));
            }
        }
        None
    })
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
