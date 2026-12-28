//! Searching the web with each service a user can choose.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use ez_protocol::{Environment, ToolResult, WebSearch};
use ez_tools::{Tool, WebTool};
use serde_json::{Value, json};

use crate::support::{TempDir, assert_error, context, output};
use crate::web::serve_once;

async fn search(content_type: &'static str, status: &'static str, body: &'static str) -> ToolResult {
    let dir = TempDir::new("web-search");
    WebTool::with_search_at(
        WebSearch::Exa,
        serve_once(content_type, status, body),
        &Environment::default(),
    )
    .run(json!({ "action": "search", "query": "rust" }), &context(&dir.path))
    .await
}

#[tokio::test]
async fn search_returns_what_the_service_found() {
    let events = "event: message\ndata: {\"method\":\"notifications/progress\"}\n\nevent: message\n\
         data: {\"id\":1,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"Title: Rust\\nURL: https://rust-lang.org\"}]}}\n\n";
    let found = search("text/event-stream", "200 OK", events).await;
    assert_eq!(
        output(&found),
        "Found with Exa:\n\nTitle: Rust\nURL: https://rust-lang.org"
    );

    let json = r#"{"id":1,"result":{"content":[]}}"#;
    assert_eq!(
        output(&search("application/json", "200 OK", json).await),
        "Found with Exa:\n\nno results"
    );
}

#[tokio::test]
async fn search_joins_the_data_lines_of_one_sse_event() {
    let events = concat!(
        "event: message\ndata: {\"method\":\"notifications/progress\",\ndata: \"progress\":1}\n\n",
        "event: message\ndata: {\"id\":1,\ndata: \"result\":{\"content\":[{\"type\":\"text\",\ndata: \"text\":\"Split over lines\"}]}}\n\n",
    );
    assert_eq!(
        output(&search("text/event-stream", "200 OK", events).await),
        "Found with Exa:\n\nSplit over lines"
    );

    let crlf = events.replace('\n', "\r\n");
    let boxed: &'static str = Box::leak(crlf.into_boxed_str());
    assert_eq!(
        output(&search("text/event-stream", "200 OK", boxed).await),
        "Found with Exa:\n\nSplit over lines"
    );
}

#[tokio::test]
async fn a_search_that_fails_says_why() {
    let limit = search("application/json", "429 Too Many Requests", "{}").await;
    assert_error(&limit, "allows no more free searches for now");
    let long = r#"{"id":1,"result":{"isError":true,"content":[{"type":"text","text":"You've hit Exa's free MCP rate limit. Do this."}]}}"#;
    assert_error(
        &search("application/json", "200 OK", long).await,
        "Exa allows no more free searches for now. A key in EXA_API_KEY lifts that",
    );
    let refused = r#"{"id":1,"result":{"isError":true,"content":[{"type":"text","text":"quota used up"}]}}"#;
    assert_error(
        &search("application/json", "200 OK", refused).await,
        "search failed: quota used up",
    );
    let error = r#"{"id":1,"error":{"code":-32602,"message":"unknown tool"}}"#;
    assert_error(
        &search("application/json", "200 OK", error).await,
        "search failed: unknown tool",
    );
    let page = search("text/html", "200 OK", "<html>Are you a person?</html>").await;
    assert_error(&page, "the search service sent no answer");
}

/// Answers one request like `serve_once`, and hands over what was asked.
fn listen_once(body: String) -> std::io::Result<(String, mpsc::Receiver<String>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let (asked, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = String::new();
        let mut piece = [0_u8; 4096];
        while let Ok(read) = stream.read(&mut piece) {
            request.push_str(&String::from_utf8_lossy(&piece[..read]));
            let whole = request.starts_with("GET") && request.ends_with("\r\n\r\n") || request.ends_with('}');
            if read == 0 || whole {
                break;
            }
        }
        let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
        let _ = write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        let _ = asked.send(request);
    });
    Ok((address, heard))
}

#[tokio::test]
async fn parallel_is_asked_in_its_way_and_answers_in_the_same_form() -> Result<(), Box<dyn std::error::Error>> {
    let list = json!({ "search_id": "s", "results": [
        { "url": "https://a.example", "title": "A", "publish_date": null, "excerpts": ["one ", "two"] },
        { "url": "https://b.example", "title": null, "excerpts": [] },
        { "url": "https://c.example", "title": "C", "excerpts": [] },
    ] });
    let body = json!({ "id": 1, "result": { "content": [{ "type": "text", "text": list.to_string() }] } });
    let (address, heard) = listen_once(body.to_string())?;
    let env = Environment::from(vec![("PARALLEL_API_KEY".to_owned(), "k-1".to_owned())]);
    let dir = TempDir::new("web-parallel");
    let found = WebTool::with_search_at(WebSearch::Parallel, address, &env)
        .run(
            json!({ "action": "search", "query": "rust", "limit": 2 }),
            &context(&dir.path),
        )
        .await;
    let expected = "Found with Parallel:\n\nTitle: A\nURL: https://a.example\none\ntwo\n\n\
                    Title: https://b.example\nURL: https://b.example";
    assert_eq!(output(&found), expected);
    let request = heard.recv()?;
    assert!(request.contains("x-api-key: k-1\r\n"), "{request}");
    let sent: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap_or_default())?;
    let arguments = json!({ "name": "web_search", "arguments": { "objective": "rust", "search_queries": ["rust"] } });
    assert_eq!(sent["params"], arguments);
    Ok(())
}

#[tokio::test]
async fn a_searxng_server_is_asked_for_json() -> Result<(), Box<dyn std::error::Error>> {
    let body = json!({ "query": "a&b", "results": [
        { "url": "https://a.example", "title": "A", "content": "About it.", "engine": "x", "score": 1.0 },
    ] });
    let (address, heard) = listen_once(body.to_string())?;
    let dir = TempDir::new("web-searxng");
    let own = WebSearch::Searxng(format!("{address}/find/"));
    let found = WebTool::new(own, &Environment::default())
        .run(json!({ "action": "search", "query": "a&b" }), &context(&dir.path))
        .await;
    let expected = "Found with SearXNG:\n\nTitle: A\nURL: https://a.example\nAbout it.";
    assert_eq!(output(&found), expected);
    let request = heard.recv()?;
    assert!(
        request.starts_with("GET /find/search?q=a%26b&format=json HTTP/1.1"),
        "{request}"
    );
    Ok(())
}

#[tokio::test]
async fn a_searxng_server_without_json_says_what_it_needs() {
    let dir = TempDir::new("web-searxng-403");
    let own = WebSearch::Searxng(serve_once("text/html", "403 Forbidden", "no"));
    let search = json!({ "action": "search", "query": "rust" });
    let refused = WebTool::new(own, &Environment::default())
        .run(search.clone(), &context(&dir.path))
        .await;
    assert_error(&refused, "needs `json` in the list `formats`");
    let page = WebSearch::Searxng(serve_once("text/html", "200 OK", "<html>"));
    let page = WebTool::new(page, &Environment::default())
        .run(search.clone(), &context(&dir.path))
        .await;
    assert_error(&page, "sent an answer that is no list");
    let nowhere = WebTool::new(WebSearch::Searxng("search".to_owned()), &Environment::default());
    assert_error(&nowhere.run(search, &context(&dir.path)).await, "is no web address");
}
