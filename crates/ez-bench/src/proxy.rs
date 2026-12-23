//! Stands between a tool and the provider. It gives every tool the same model, counts its tokens, and is the only
//! one that knows the API key.

use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, bail};
use reqwest::{Client, Response};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::usage::{self, Usage};

/// The requests that cost tokens. Every other one is answered with 404 and goes nowhere.
const PATHS: [&str; 3] = ["/v1/chat/completions", "/v1/messages", "/v1/responses"];

/// Headers of the API formats that the provider has to see.
const HEADERS: [&str; 4] = ["accept", "anthropic-beta", "anthropic-version", "content-type"];

/// Where the requests go.
#[derive(Debug, Clone)]
pub(crate) struct Upstream {
    pub(crate) address: String,
    pub(crate) key: String,
    pub(crate) model: String,
}

/// What a tool asked for in one run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Counts {
    pub(crate) usage: Usage,
    /// Requests that failed, or whose tokens are not known.
    pub(crate) problems: Vec<String>,
}

pub(crate) struct Proxy {
    pub(crate) port: u16,
    counts: Arc<Mutex<Counts>>,
    serving: JoinHandle<()>,
}

impl Proxy {
    pub(crate) async fn start(upstream: Upstream) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let counts = Arc::new(Mutex::new(Counts::default()));
        let shared = Arc::clone(&counts);
        let client = Client::new();
        let serving = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (client, upstream, counts) = (client.clone(), upstream.clone(), Arc::clone(&shared));
                tokio::spawn(async move {
                    let counted = pass_on(stream, &client, &upstream).await;
                    let mut counts = counts.lock().unwrap_or_else(PoisonError::into_inner);
                    match counted {
                        Ok(Some(usage)) => counts.usage += usage,
                        Ok(None) => {}
                        Err(error) => counts.problems.push(format!("{error:#}")),
                    }
                });
            }
        });
        Ok(Self { port, counts, serving })
    }

    /// Stops listening, and tells what was counted.
    pub(crate) fn stop(self) -> Counts {
        self.serving.abort();
        self.counts.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

struct Asked {
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// Answers one request. `None` when it was not one for the model.
async fn pass_on(mut stream: TcpStream, client: &Client, upstream: &Upstream) -> Result<Option<Usage>> {
    let asked = hear(&mut stream).await?;
    let path = asked.path.split('?').next().unwrap_or_default();
    if !PATHS.contains(&path) {
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .await?;
        return Ok(None);
    }
    let mut body: Value = serde_json::from_slice(&asked.body).context("the request is not JSON")?;
    body["model"] = Value::from(upstream.model.as_str());
    let mut request = client
        .post(format!("{}{}", upstream.address, asked.path))
        .bearer_auth(&upstream.key)
        .header("x-api-key", &upstream.key);
    for (name, value) in asked
        .headers
        .iter()
        .filter(|(name, _)| HEADERS.contains(&name.as_str()))
    {
        request = request.header(name, value);
    }
    let reply = request.body(body.to_string()).send().await?;
    let status = reply.status();
    let text = give_back(&mut stream, reply).await?;
    if !status.is_success() {
        let start: String = text.chars().take(300).collect();
        bail!("{path} answered {status}: {start}");
    }
    usage::read(&text).map(Some)
}

async fn hear(stream: &mut TcpStream) -> Result<Asked> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).await?;
    let path = first.split(' ').nth(1).context("not a request")?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await?;
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        headers.push((name.to_lowercase(), value.trim().to_owned()));
    }
    let header = |wanted: &str| headers.iter().find(|(name, _)| name == wanted).map(|(_, value)| value);
    let mut body = Vec::new();
    if header("transfer-encoding").is_some_and(|coding| coding.eq_ignore_ascii_case("chunked")) {
        loop {
            let mut size = String::new();
            reader.read_line(&mut size).await?;
            let size = u64::from_str_radix(size.trim(), 16)?;
            let start = body.len();
            // Two more bytes end each chunk.
            (&mut reader).take(size + 2).read_to_end(&mut body).await?;
            body.truncate(start + usize::try_from(size)?);
            if size == 0 {
                break;
            }
        }
    } else if let Some(length) = header("content-length") {
        (&mut reader).take(length.parse()?).read_to_end(&mut body).await?;
    }
    Ok(Asked { path, headers, body })
}

/// Hands every piece on as it comes. The end of the connection is the end of the reply.
async fn give_back(stream: &mut TcpStream, mut reply: Response) -> Result<String> {
    let kind = reply.headers().get("content-type").and_then(|kind| kind.to_str().ok());
    let head = format!(
        "HTTP/1.1 {}\r\ncontent-type: {}\r\nconnection: close\r\n\r\n",
        reply.status(),
        kind.unwrap_or("application/json")
    );
    stream.write_all(head.as_bytes()).await?;
    let mut all = Vec::new();
    while let Some(piece) = reply.chunk().await? {
        all.extend_from_slice(&piece);
        stream.write_all(&piece).await?;
    }
    stream.shutdown().await?;
    Ok(String::from_utf8_lossy(&all).into_owned())
}

#[cfg(test)]
mod tests {
    use anyhow::Result;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::{Proxy, Upstream};

    async fn ask(port: u16, request: String) -> Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply).await?;
        Ok(reply)
    }

    async fn check() -> Result<()> {
        let provider = TcpListener::bind("127.0.0.1:0").await?;
        let address = format!("http://{}", provider.local_addr()?);
        let heard = tokio::spawn(async move {
            let (mut stream, _) = provider.accept().await?;
            let mut buffer = vec![0; 4096];
            let mut seen = String::new();
            while !seen.contains("}") {
                let read = stream.read(&mut buffer).await?;
                seen.push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
            let reply = r#"{"usage":{"prompt_tokens":5,"completion_tokens":2}}"#;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", reply.len());
            stream.write_all(format!("{head}{reply}").as_bytes()).await?;
            anyhow::Ok(seen)
        });
        let proxy = Proxy::start(Upstream {
            address,
            key: "real-key".to_owned(),
            model: "approved".to_owned(),
        })
        .await?;
        let elsewhere = ask(proxy.port, "GET /v1/models HTTP/1.1\r\n\r\n".to_owned()).await?;
        assert!(elsewhere.starts_with("HTTP/1.1 404"), "{elsewhere}");
        let body = r#"{"model":"dear-one"}"#;
        let head = "POST /v1/chat/completions HTTP/1.1\r\nauthorization: Bearer none\r\n";
        let reply = ask(
            proxy.port,
            format!("{head}content-length: {}\r\n\r\n{body}", body.len()),
        )
        .await?;
        assert!(reply.ends_with(r#""completion_tokens":2}}"#), "{reply}");
        let seen = heard.await??;
        assert!(
            seen.contains(r#""model":"approved""#) && seen.contains("Bearer real-key"),
            "{seen}"
        );
        assert!(!seen.contains("dear-one") && !seen.contains("Bearer none"), "{seen}");
        while proxy.counts.lock().is_ok_and(|counts| counts.usage.requests == 0) {
            tokio::task::yield_now().await;
        }
        let counts = proxy.stop();
        assert_eq!((counts.usage.input, counts.usage.output), (5, 2));
        assert!(counts.problems.is_empty(), "{:?}", counts.problems);
        Ok(())
    }

    #[test]
    fn every_request_uses_the_one_model_and_the_real_key() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        runtime.block_on(check())
    }
}
