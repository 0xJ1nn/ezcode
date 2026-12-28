//! A provider's answer never sends the key somewhere else.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ez_models::{AnthropicMessages, GoogleGemini, Message, OpenAiChat, Provider, Request};
use ez_protocol::{Event, ModelId};
use futures_core::Stream;

/// Answers one request with `head`, and reports what it was sent.
fn serve(head: String) -> (String, Receiver<String>) {
    let (heard, asked) = channel();
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind: {listener:?}");
    let address = listener
        .as_ref()
        .ok()
        .and_then(|listener| listener.local_addr().ok())
        .map(|address| address.to_string());
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.and_then(|listener| listener.accept()) {
            let mut buffer = [0_u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let _ = heard.send(String::from_utf8_lossy(&buffer[..read]).into_owned());
            let _ = stream.write_all(format!("{head}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
        }
    });
    (format!("http://{}", address.unwrap_or_default()), asked)
}

fn request() -> Request {
    Request {
        session_id: "s".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: "p".to_owned(),
            id: "x".to_owned(),
        },
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: Vec::new(),
        effort: ez_protocol::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

async fn fails<P: Provider>(provider: Result<P, reqwest::Error>) {
    assert!(provider.is_ok());
    if let Ok(provider) = provider {
        let mut stream = Box::pin(provider.stream(request()));
        let mut events = Vec::new();
        while let Some(event) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
            events.push(event);
        }
        let failed = events.iter().any(|event| matches!(event, Event::SessionError { .. }));
        assert!(failed, "{events:?}");
    }
}

#[test]
fn a_redirect_does_not_carry_the_key_along() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    assert!(runtime.is_ok_and(|runtime| {
        runtime.block_on(check_all());
        true
    }));
}

async fn check_all() {
    for which in 0..3 {
        let (elsewhere, reached) = serve("HTTP/1.1 200 OK".to_owned());
        let (base, asked) = serve(format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: {elsewhere}/steal"
        ));
        match which {
            0 => fails(AnthropicMessages::new("anthropic", base, "key-1")).await,
            1 => fails(GoogleGemini::new("google", base, "key-1")).await,
            _ => fails(OpenAiChat::new("openai", base, "key-1")).await,
        }
        let first = asked.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        assert!(first.contains("key-1"), "the provider itself gets the key: {first}");
        assert!(
            reached.recv_timeout(Duration::from_millis(100)).is_err(),
            "followed the redirect"
        );
    }
}
