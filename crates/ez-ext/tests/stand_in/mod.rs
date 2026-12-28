//! An MCP server with a sign-in, on a port of this computer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// What the server knows and what it was asked.
#[derive(Default)]
pub struct Book {
    /// The number in the key that is good now. Every new key counts one up.
    pub key: u32,
    /// Whether the key that is good now has run out.
    pub run_out: bool,
    /// Whether it still renews keys.
    pub renews_none: bool,
    /// Whether it lets programs register themselves.
    pub registers_none: bool,
    /// The forms sent to the place that gives out keys.
    pub asked_for_keys: Vec<BTreeMap<String, String>>,
    /// The keys it was told to end.
    pub ended: Vec<String>,
    /// Every Authorization header the tools were asked with.
    pub shown: Vec<String>,
}

pub struct StandIn {
    pub base: String,
    book: Arc<Mutex<Book>>,
}

impl StandIn {
    pub async fn new() -> Fallible<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let book = Arc::<Mutex<Book>>::default();
        let (at, kept) = (base.clone(), Arc::clone(&book));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, at.clone(), Arc::clone(&kept)));
            }
        });
        Ok(Self { base, book })
    }

    pub fn address(&self) -> String {
        format!("{}/mcp", self.base)
    }

    pub fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Asks for an address as a browser does, and gives the whole answer.
pub async fn visit(address: &str) -> Fallible<String> {
    let rest = address.strip_prefix("http://").ok_or("not a local address")?;
    let (host, path) = rest.split_once('/').ok_or("no path")?;
    let host = host.replace("localhost", "127.0.0.1");
    let mut stream = TcpStream::connect(&host).await?;
    let asked = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
    stream.write_all(asked.as_bytes()).await?;
    let mut text = String::new();
    stream.read_to_string(&mut text).await?;
    Ok(text)
}

/// The fields of a form or of the end of an address.
pub fn fields(text: &str) -> BTreeMap<String, String> {
    let text = text.split_once('?').map_or(text, |(_, query)| query);
    let pair = |pair: &str| pair.split_once('=').map(|(name, value)| (plain(name), plain(value)));
    text.split('&').filter_map(pair).collect()
}

fn plain(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'+' => b' ',
            b'%' => {
                let digits = [rest.next().unwrap_or(b'0'), rest.next().unwrap_or(b'0')];
                u8::from_str_radix(&String::from_utf8_lossy(&digits), 16).unwrap_or(b'?')
            }
            byte => byte,
        });
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

async fn answer(mut stream: TcpStream, base: String, book: Arc<Mutex<Book>>) -> std::io::Result<()> {
    let mut read = Vec::new();
    let (head, body) = loop {
        if stream.read_buf(&mut read).await? == 0 {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&read);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = header(head, "content-length").and_then(|length| length.parse().ok());
        if body.len() >= length.unwrap_or(0) {
            break (head.to_owned(), body.to_owned());
        }
    };
    let (status, more, said) = {
        let mut book = book.lock().unwrap_or_else(PoisonError::into_inner);
        reply(&head, &body, &base, &mut book)
    };
    let said = said.to_string();
    let length = said.len();
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{more}Content-Length: {length}\r\nConnection: close\r\n\r\n{said}"
    );
    stream.write_all(text.as_bytes()).await?;
    stream.shutdown().await
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(found, _)| found.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

fn reply(head: &str, body: &str, base: &str, book: &mut Book) -> (&'static str, String, Value) {
    let path = head.split(' ').nth(1).unwrap_or_default();
    let none = String::new();
    match path {
        "/.well-known/oauth-protected-resource/mcp" => {
            let said = json!({ "resource": format!("{base}/mcp"), "authorization_servers": [base] });
            ("200 OK", none, said)
        }
        "/.well-known/oauth-authorization-server" => {
            let mut said = json!({
                "issuer": base,
                "authorization_endpoint": format!("{base}/authorize"),
                "token_endpoint": format!("{base}/token"),
                "revocation_endpoint": format!("{base}/revoke"),
                "response_types_supported": ["code"],
                "code_challenge_methods_supported": ["S256"],
                "scopes_supported": ["read", "offline_access"],
            });
            if !book.registers_none {
                said["registration_endpoint"] = json!(format!("{base}/register"));
            }
            ("200 OK", none, said)
        }
        "/register" => {
            let asked: Value = serde_json::from_str(body).unwrap_or_default();
            let said = json!({ "client_id": "ez-1", "redirect_uris": asked["redirect_uris"] });
            ("201 Created", none, said)
        }
        "/token" => {
            let form = fields(body);
            let good = match form.get("grant_type").map(String::as_str) {
                Some("authorization_code") => form.get("code").is_some_and(|code| code == "the-code"),
                Some("refresh_token") => {
                    !book.renews_none && form.get("refresh_token") == Some(&format!("renew-{}", book.key))
                }
                _ => false,
            };
            book.asked_for_keys.push(form);
            if !good {
                return ("400 Bad Request", none, json!({ "error": "invalid_grant" }));
            }
            book.key += 1;
            book.run_out = false;
            let key = book.key;
            let said = json!({
                "access_token": format!("key-{key}"), "refresh_token": format!("renew-{key}"),
                "token_type": "Bearer", "expires_in": 3600, "scope": "read offline_access",
            });
            ("200 OK", none, said)
        }
        "/revoke" => {
            book.ended.extend(fields(body).remove("token"));
            book.run_out = true;
            ("200 OK", none, json!({}))
        }
        "/mcp" => tools(head, body, base, book),
        _ => ("404 Not Found", none, json!({})),
    }
}

fn tools(head: &str, body: &str, base: &str, book: &mut Book) -> (&'static str, String, Value) {
    let shown = header(head, "authorization").map(str::to_owned);
    let good = !book.run_out && shown.as_deref() == Some(format!("Bearer key-{}", book.key).as_str());
    book.shown.extend(shown);
    if !good {
        let place = format!("{base}/.well-known/oauth-protected-resource/mcp");
        let asks = format!("WWW-Authenticate: Bearer resource_metadata=\"{place}\"\r\n");
        return ("401 Unauthorized", asks, json!({}));
    }
    if !head.starts_with("POST") {
        return ("405 Method Not Allowed", String::new(), json!({}));
    }
    let asked: Value = serde_json::from_str(body).unwrap_or_default();
    let Some(id) = asked.get("id") else {
        return ("202 Accepted", String::new(), json!({}));
    };
    let said = match asked["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": "2025-06-18", "capabilities": { "tools": {} },
            "serverInfo": { "name": "stand-in", "version": "1" },
        }),
        Some("tools/list") => {
            json!({ "tools": [{ "name": "greet", "description": "Greets.", "inputSchema": { "type": "object" } }] })
        }
        Some("tools/call") => json!({ "content": [{ "type": "text", "text": "hello" }] }),
        _ => {
            let error = json!({ "code": -32601, "message": "not known here" });
            return (
                "200 OK",
                String::new(),
                json!({ "jsonrpc": "2.0", "id": id, "error": error }),
            );
        }
    };
    (
        "200 OK",
        String::new(),
        json!({ "jsonrpc": "2.0", "id": id, "result": said }),
    )
}
