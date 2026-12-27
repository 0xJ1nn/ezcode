//! How long a provider may stay silent or refuse, and how much of a refusal is read.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::pin::Pin;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use ez_models::{Message, OpenAiChat, Provider, Request};
use ez_protocol::{Event, ModelId};
use futures_core::Stream;
use tokio::time::timeout;

type Command = (Vec<u8>, Sender<()>);

fn runtime() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().ok()
}

fn paused() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .ok()
}

fn request() -> Request {
    Request {
        session_id: "s".to_owned(),
        message_id: "m".to_owned(),
        model: ModelId {
            provider: "local".to_owned(),
            id: "x".to_owned(),
        },
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: Vec::new(),
        effort: ez_models::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

async fn next_event<S: Stream<Item = Event>>(stream: &mut Pin<Box<S>>) -> Option<Event> {
    poll_fn(|cx| stream.as_mut().poll_next(cx)).await
}

/// A server that writes each command it is given, then reports that it wrote it.
fn scripted() -> Option<(String, Sender<Command>)> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let address = listener.local_addr().ok()?.to_string();
    let (commands, waiting) = channel::<Command>();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut buffer = [0_u8; 4096];
        let _ = stream.read(&mut buffer);
        while let Ok((bytes, done)) = waiting.recv_timeout(Duration::from_secs(5)) {
            if bytes.is_empty() || stream.write_all(&bytes).is_err() {
                break;
            }
            if done.send(()).is_err() {
                break;
            }
        }
    });
    Some((format!("http://{address}"), commands))
}

fn written(commands: &Sender<Command>, bytes: Vec<u8>) -> tokio::task::JoinHandle<()> {
    let (done, was_written) = channel();
    let _ = commands.send((bytes, done));
    tokio::task::spawn_blocking(move || {
        let _ = was_written.recv_timeout(Duration::from_secs(5));
    })
}

fn stop(commands: &Sender<Command>) {
    let (done, _) = channel();
    let _ = commands.send((Vec::new(), done));
}

#[test]
fn a_reply_that_does_not_begin_in_half_an_hour_is_retryable() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("local", base, "") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let _ = written(&commands, b"HTTP/1.1 200 OK\r\n".to_vec()).await;
        tokio::time::advance(Duration::from_secs(20 * 60)).await;
        // Headers are not a reply yet, so they give it no more time.
        let _ = written(&commands, b"Content-Type: text/event-stream\r\n\r\n".to_vec()).await;
        let result = timeout(Duration::from_secs(11 * 60), next_event(&mut stream)).await;
        stop(&commands);
        matches!(
            result,
            Ok(Some(Event::SessionError {
                message,
                retryable: true,
                ..
            })) if message.contains("sent nothing for 30 minutes")
        )
    });
    assert!(done);
}

#[test]
fn a_reply_silent_between_chunks_is_retryable() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("local", base, "") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let _ready = written(
            &commands,
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n"
                .to_vec(),
        );
        let first = timeout(Duration::from_secs(6 * 60), next_event(&mut stream)).await;
        let second = timeout(Duration::from_secs(6 * 60), next_event(&mut stream)).await;
        stop(&commands);
        let first = matches!(first, Ok(Some(Event::MessageDelta { ref text, .. })) if text == "hi");
        let second = matches!(
            second,
            Ok(Some(Event::SessionError {
                message,
                retryable: true,
                ..
            })) if message.contains("sent nothing for 5 minutes")
        );
        first && second
    });
    assert!(done);
}

#[test]
fn a_reply_longer_than_the_silence_limit_still_finishes() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("local", base, "") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let mut first = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n".to_vec();
        first.extend_from_slice(b"data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n");
        let ready = written(&commands, first);
        let first = timeout(Duration::from_secs(6 * 60), next_event(&mut stream)).await;
        let _ = ready.await;
        tokio::time::advance(Duration::from_secs(4 * 60)).await;
        let ready = written(
            &commands,
            b"data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\n".to_vec(),
        );
        let second = timeout(Duration::from_secs(6 * 60), next_event(&mut stream)).await;
        let _ = ready.await;
        tokio::time::advance(Duration::from_secs(4 * 60)).await;
        let ready = written(&commands, b"data: [DONE]\n\n".to_vec());
        let done = timeout(Duration::from_secs(6 * 60), next_event(&mut stream)).await;
        let _ = ready.await;
        stop(&commands);
        matches!(first, Ok(Some(Event::MessageDelta { ref text, .. })) if text == "a")
            && matches!(second, Ok(Some(Event::MessageDelta { ref text, .. })) if text == "b")
            && matches!(done, Ok(Some(Event::MessageDone { .. })))
    });
    assert!(done);
}

#[test]
fn reading_a_refusal_stops_after_thirty_seconds() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("local", base, "") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let _ready = written(
            &commands,
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 100\r\n\r\n".to_vec(),
        );
        let result = timeout(Duration::from_secs(60), next_event(&mut stream)).await;
        stop(&commands);
        matches!(
            result,
            Ok(Some(Event::SessionError {
                message,
                retryable: false,
                ..
            })) if message == "the local key was refused (HTTP 401); check the key"
        )
    });
    assert!(done);
}

fn refusal_for(body: Vec<u8>) -> Option<String> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let address = listener.local_addr().ok()?.to_string();
    let head = format!(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    let runtime = runtime()?;
    runtime.block_on(async {
        let provider = OpenAiChat::new("local", format!("http://{address}"), "").ok()?;
        let mut stream = Box::pin(provider.stream(request()));
        while let Some(event) = next_event(&mut stream).await {
            if let Event::SessionError { message, .. } = event {
                return Some(message);
            }
        }
        None
    })
}

#[test]
fn a_refusal_reads_a_reason_past_16_kib_but_stops_at_64_kib() {
    let body = |prefix: usize, reason: &str| {
        let mut body = vec![b' '; prefix];
        body.extend_from_slice(format!("{{\"error\":{{\"message\":\"{reason}\"}}}}").as_bytes());
        body
    };
    let late = refusal_for(body(48 * 1024, "late reason")).unwrap_or_default();
    assert!(late.contains("late reason"), "{late}");
    let too_late = refusal_for(body(64 * 1024, "too late")).unwrap_or_default();
    assert!(!too_late.contains("too late"), "{too_late}");
}

#[test]
fn dropping_the_stream_stops_reading_a_refusal() {
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind: {listener:?}");
    let Ok(listener) = listener else { return };
    let address = listener.local_addr().map(|at| at.to_string()).unwrap_or_default();
    let (sent, headers_sent) = tokio::sync::oneshot::channel();
    let (closed, was_closed) = channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut buffer = [0_u8; 4096];
        let _ = stream.read(&mut buffer);
        let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 100\r\n\r\n");
        let _ = sent.send(());
        let _ = closed.send(stream.read(&mut buffer).unwrap_or(0));
    });
    let Some(runtime) = runtime() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("local", format!("http://{address}"), "") else {
            return false;
        };
        let stream = Box::pin(provider.stream(request()));
        if headers_sent.await.is_err() {
            return false;
        }
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
        drop(stream);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        true
    });
    assert!(done);
    assert_eq!(was_closed.recv_timeout(Duration::from_secs(5)), Ok(0));
}

#[test]
fn a_failed_request_says_its_cause_without_the_address_query() {
    let Some(listener) = TcpListener::bind("127.0.0.1:0").ok() else {
        return;
    };
    let Ok(address) = listener.local_addr() else {
        return;
    };
    drop(listener);
    let Some(runtime) = runtime() else { return };
    let message = runtime.block_on(async {
        let base = format!("http://{address}/v1?api_key=secret-value");
        let Ok(provider) = OpenAiChat::new("local", base, "") else {
            return String::new();
        };
        let mut stream = Box::pin(provider.stream(request()));
        while let Some(event) = next_event(&mut stream).await {
            if let Event::SessionError { message, .. } = event {
                return message;
            }
        }
        String::new()
    });
    assert!(message.contains("could not be read"), "{message}");
    assert!(message.to_lowercase().contains("refused"), "{message}");
    assert!(
        !message.contains("secret-value") && !message.contains("api_key"),
        "{message}"
    );
}

#[test]
fn a_hosted_reply_must_begin_within_ten_minutes() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("deepseek", base, "key") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let _ = written(&commands, b"HTTP/1.1 200 OK\r\n".to_vec()).await;
        tokio::time::advance(Duration::from_secs(6 * 60)).await;
        let _ = written(&commands, b"Content-Type: text/event-stream\r\n\r\n".to_vec()).await;
        let result = timeout(Duration::from_secs(5 * 60), next_event(&mut stream)).await;
        stop(&commands);
        matches!(
            result,
            Ok(Some(Event::SessionError {
                message,
                retryable: true,
                ..
            })) if message.contains("sent nothing for 10 minutes")
        )
    });
    assert!(done);
}

#[test]
fn a_hosted_reply_is_stopped_after_an_hour() {
    let Some(runtime) = paused() else { return };
    let Some((base, commands)) = scripted() else { return };
    let done = runtime.block_on(async {
        let Ok(provider) = OpenAiChat::new("deepseek", base, "key") else {
            return false;
        };
        let mut stream = Box::pin(provider.stream(request()));
        let mut first = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n".to_vec();
        first.extend_from_slice(b"data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n");
        let ready = written(&commands, first);
        let first = timeout(Duration::from_secs(2 * 60), next_event(&mut stream)).await;
        let _ = ready.await;
        if !matches!(first, Ok(Some(Event::MessageDelta { .. }))) {
            stop(&commands);
            return false;
        }
        for _ in 0..16 {
            tokio::time::advance(Duration::from_secs(4 * 60)).await;
            let ready = written(
                &commands,
                b"data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\n".to_vec(),
            );
            let event = timeout(Duration::from_secs(2 * 60), next_event(&mut stream)).await;
            let _ = ready.await;
            if let Ok(Some(Event::SessionError { message, retryable, .. })) = event {
                stop(&commands);
                return message.contains("ran longer than 60 minutes") && !retryable;
            }
        }
        stop(&commands);
        false
    });
    assert!(done);
}
