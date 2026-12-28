//! A strict Chat server that refuses optional fields is retried once with the plainer request.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ez_models::{Limits, Message, OpenAiChat, Provider, Request, ToolSpec};
use ez_protocol::{Effort, Event, ModelId, Thinks};
use futures_core::Stream;
use serde_json::{Value, json};

fn head_length(head: &str) -> Option<usize> {
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    Some(head.len() + 4 + length.unwrap_or(0))
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut data = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..at]);
            let total = head_length(&head).unwrap_or(data.len());
            if data.len() >= total {
                break;
            }
        }
        let read = stream.read(&mut buffer).unwrap_or(0);
        if read == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8_lossy(&data).into_owned()
}

fn reply(stream: &mut std::net::TcpStream, body: &str, content_type: &str, status: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

/// Serves the refusal to the first request and the reply to the second; hands back both requests.
fn serve_strict() -> (String, Receiver<String>, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind: {listener:?}");
    let base = listener
        .as_ref()
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| format!("http://{a}/v1"))
        .unwrap_or_default();
    let (first_tx, first_rx) = channel();
    let (second_tx, second_rx) = channel();
    std::thread::spawn(move || {
        let Ok(listener) = listener else { return };
        for index in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let raw = read_request(&mut stream);
            if index == 0 {
                let _ = first_tx.send(raw);
                let body = r#"{"error":{"message":"Unrecognized request argument supplied: stream_options"}}"#;
                reply(&mut stream, body, "application/json", "400 Bad Request");
            } else {
                let _ = second_tx.send(raw);
                let body = concat!(
                    "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"fine\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n"
                );
                reply(&mut stream, body, "text/event-stream", "200 OK");
            }
        }
    });
    (base, first_rx, second_rx)
}

fn sample_request() -> Request {
    Request {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: "deepseek".to_owned(),
            id: "deepseek-v4-pro".to_owned(),
        },
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: vec![ToolSpec {
            name: "read".to_owned(),
            description: "Reads a file".to_owned(),
            input_schema: json!({
                "$schema": "http://json-schema.org/draft-07/schema#",
                "title": "ReadInput",
                "type": "object",
                "properties": { "path": { "title": "Path", "type": "string" } }
            }),
        }],
        effort: Effort::High,
        limits: Limits {
            thinks: Thinks {
                levels: vec![Effort::Low, Effort::High],
                can_stop: true,
                budget: false,
            },
            max_output: Some(1000),
            ..Limits::default()
        },
    }
}

fn body_of(raw: &str) -> Value {
    let (_, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
    serde_json::from_str(body).unwrap_or(Value::Null)
}

#[test]
fn a_strict_server_refusing_stream_options_gets_a_plainer_retry() {
    let (base, first_rx, second_rx) = serve_strict();
    let provider = OpenAiChat::new("deepseek", base, "key");
    assert!(provider.is_ok());
    let Ok(provider) = provider else { return };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    assert!(runtime.is_ok());
    let Ok(runtime) = runtime else { return };
    let mut events: Vec<Event> = Vec::new();
    runtime.block_on(async {
        let mut stream = Box::pin(provider.stream(sample_request()));
        while let Some(event) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
            events.push(event);
        }
    });
    let reply: String = events
        .iter()
        .filter_map(|event| match event {
            Event::MessageDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(reply, "fine");
    assert!(
        !events.iter().any(|event| matches!(event, Event::SessionError { .. })),
        "{events:?}"
    );

    let first = body_of(&first_rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default());
    let second = body_of(&second_rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default());
    assert_eq!(first["stream_options"]["include_usage"], true);
    assert!(first.get("reasoning_effort").is_some() || first.get("thinking").is_some());
    assert_eq!(
        first["tools"][0]["function"]["parameters"]["$schema"],
        "http://json-schema.org/draft-07/schema#"
    );

    assert!(second.get("stream_options").is_none(), "{second}");
    assert!(second.get("reasoning_effort").is_none(), "{second}");
    assert!(second.get("thinking").is_none(), "{second}");
    let parameters = &second["tools"][0]["function"]["parameters"];
    assert!(parameters.get("$schema").is_none(), "{parameters}");
    assert!(parameters.get("title").is_none(), "{parameters}");
    assert!(parameters["properties"]["path"].get("title").is_none(), "{parameters}");
    assert_eq!(parameters["properties"]["path"]["type"], "string");
    assert_eq!(second["max_tokens"], 1000);
    assert_eq!(second["messages"][0]["content"], "hi");
}
