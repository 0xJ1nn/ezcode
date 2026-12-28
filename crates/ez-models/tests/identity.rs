//! Every provider request names ez, and OpenCode conversations keep a stable session header.

use std::future::poll_fn;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ez_models::{
    AnthropicMessages, BedrockConverse, GoogleGemini, Message, MistralChat, OpenAiChat, OpenAiResponses, Provider,
    Request,
};

use ez_protocol::ModelId;
use futures_core::Stream;

fn response() -> &'static [u8] {
    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
}

fn head_and_length(head: &str) -> Option<usize> {
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    Some(head.len() + 4 + length.unwrap_or(0))
}

/// Answers one request, and reports the whole of it.
fn serve() -> (String, Receiver<String>) {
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
            let mut data = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..at]);
                    let total = head_and_length(&head).unwrap_or(data.len());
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
            let _ = heard.send(String::from_utf8_lossy(&data).into_owned());
            let _ = stream.write_all(response());
        }
    });
    (format!("http://{}", address.unwrap_or_default()), asked)
}

fn request(provider: &str) -> Request {
    Request {
        session_id: "s-42".to_owned(),
        message_id: "m-1".to_owned(),
        model: ModelId {
            provider: provider.to_owned(),
            id: "test-model".to_owned(),
        },
        messages: vec![Message::User { text: "hi".to_owned() }],
        tools: Vec::new(),
        effort: ez_protocol::Effort::Medium,
        limits: ez_models::Limits::default(),
    }
}

fn capture<F, P>(provider: &str, make: F) -> String
where
    F: FnOnce(&str) -> Result<P, reqwest::Error>,
    P: Provider,
{
    let (base, asked) = serve();
    let built = make(&base);
    assert!(built.is_ok());
    if let Ok(built) = built {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        assert!(runtime.is_ok());
        if let Ok(runtime) = runtime {
            runtime.block_on(async {
                let mut stream = Box::pin(built.stream(request(provider)));
                while poll_fn(|cx| stream.as_mut().poll_next(cx)).await.is_some() {}
            });
        }
    }
    asked.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
}

fn lower(request: &str) -> String {
    request.to_ascii_lowercase()
}

fn user_agent() -> String {
    format!(
        "user-agent: ezcode/{} (+https://github.com/0xj1nn/ezcode)",
        env!("CARGO_PKG_VERSION")
    )
}

#[test]
fn every_style_of_provider_sends_the_user_agent_and_opencode_headers() {
    let sent = [
        capture("opencode", |base| OpenAiChat::new("opencode", base, "key")),
        capture("opencode", |base| OpenAiResponses::new("opencode", base, "key")),
        capture("opencode", |base| AnthropicMessages::new("opencode", base, "key")),
        capture("opencode", |base| GoogleGemini::new("opencode", base, "key")),
    ];
    for request in sent {
        let request = lower(&request);
        assert!(request.contains(&user_agent()), "{request}");
        assert!(request.contains("x-opencode-session: s-42"), "{request}");
        assert!(request.contains("x-opencode-client: ezcode"), "{request}");
        assert!(
            request.contains("http-referer: https://get-ezcode.pages.dev"),
            "{request}"
        );
        assert!(request.contains("x-title: ezcode"), "{request}");
    }
}

fn attributed(provider: &str) -> String {
    lower(&capture(provider, |base| OpenAiChat::new(provider, base, "key")))
}

#[test]
fn documented_provider_attribution_headers_reach_each_provider() {
    let router = attributed("openrouter");
    assert!(
        router.contains("http-referer: https://get-ezcode.pages.dev"),
        "{router}"
    );
    assert!(router.contains("x-openrouter-title: ezcode"), "{router}");
    assert!(router.contains("x-openrouter-categories: cli-agent"), "{router}");
    assert!(router.contains("x-session-id: s-42"), "{router}");

    for provider in [
        "vercel",
        "fireworks-ai",
        "zenmux",
        "kimi-coding",
        "moonshotai",
        "nvidia",
    ] {
        let request = attributed(provider);
        assert!(
            request.contains("http-referer: https://get-ezcode.pages.dev"),
            "{provider}: {request}"
        );
        assert!(request.contains("x-title: ezcode"), "{provider}: {request}");
    }

    let google = lower(&capture("google", |base| GoogleGemini::new("google", base, "key")));
    assert!(
        google.contains(&format!("x-goog-api-client: ezcode/{}", env!("CARGO_PKG_VERSION"))),
        "{google}"
    );

    let nvidia = attributed("nvidia");
    assert!(nvidia.contains("x-billing-invoke-origin: ezcode"), "{nvidia}");

    let cerebras = attributed("cerebras");
    assert!(
        cerebras.contains("x-cerebras-3rd-party-integration: ezcode"),
        "{cerebras}"
    );

    let commandcode = attributed("commandcode");
    assert!(commandcode.contains("commandcode-session-id: s-42"), "{commandcode}");

    let kilo = attributed("kilo");
    assert!(
        kilo.contains(&format!("x-kilocode-version: ezcode/{}", env!("CARGO_PKG_VERSION"))),
        "{kilo}"
    );
    assert!(kilo.contains("x-kilocode-taskid: s-42"), "{kilo}");

    let gateway = attributed("llmgateway");
    assert!(gateway.contains("x-source: ezcode"), "{gateway}");
    assert!(gateway.contains("x-session-id: s-42"), "{gateway}");

    let xai = attributed("xai");
    assert!(xai.contains("x-grok-conv-id: s-42"), "{xai}");

    let cohere = attributed("cohere");
    assert!(cohere.contains("x-client-name: ezcode"), "{cohere}");
}

#[test]
fn other_providers_get_the_user_agent_and_no_opencode_headers() {
    let request = lower(&capture("acme", |base| OpenAiChat::new("acme", base, "key")));
    assert!(request.contains(&user_agent()), "{request}");
    assert!(!request.contains("x-opencode-session"), "{request}");
    assert!(!request.contains("x-opencode-client"), "{request}");
    assert!(!request.contains("http-referer"), "{request}");
    assert!(!request.contains("x-goog-api-client"), "{request}");
}

#[test]
fn mistral_and_bedrock_also_name_ez() {
    let mistral = lower(&capture("mistral", |base| MistralChat::new(base, "key")));
    let bedrock = lower(&capture("bedrock", |base| {
        BedrockConverse::new("us-east-1", "key").map(|provider| provider.with_base_url(base))
    }));
    for request in [mistral, bedrock] {
        assert!(request.contains(&user_agent()), "{request}");
    }
}
