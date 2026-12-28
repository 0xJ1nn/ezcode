//! The web tool's behaviour, against local loopback HTTP servers.

use crate::support::{TempDir, assert_error, context, output};
use ez_tools::{Tool, WebTool};
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;

pub(crate) fn serve_once(content_type: &'static str, status: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0");
    assert!(listener.is_ok(), "cannot bind loopback socket: {listener:?}");
    let Ok(listener) = listener else {
        return String::new();
    };
    let addr = listener.local_addr().map(|a| a.to_string()).unwrap_or_default();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0_u8; 1024];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn fetch_converts_html_to_markdown() {
    let base = serve_once(
        "text/html; charset=utf-8",
        "200 OK",
        "<html><head><style>p{}</style></head><body><h1>Docs</h1><p>Read <code>ez</code>.</p></body></html>",
    );
    let dir = TempDir::new("web-fetch");
    let result = WebTool::for_local_tests()
        .run(json!({ "action": "fetch", "url": base }), &context(&dir.path))
        .await;
    assert_eq!(output(&result), "# Docs\n\nRead `ez`.");
}

#[tokio::test]
async fn fetch_converts_html_with_an_uppercase_content_type() {
    let base = serve_once(
        "text/HTML; charset=utf-8",
        "200 OK",
        "<html><body><h1>Caps</h1></body></html>",
    );
    let dir = TempDir::new("web-fetch-caps");
    let result = WebTool::for_local_tests()
        .run(json!({ "action": "fetch", "url": base }), &context(&dir.path))
        .await;
    assert_eq!(output(&result), "# Caps");
}

#[tokio::test]
async fn fetch_refuses_non_http_schemes_and_reports_http_errors() {
    let dir = TempDir::new("web-errors");
    let bad = WebTool::default()
        .run(
            json!({ "action": "fetch", "url": "file:///etc/passwd" }),
            &context(&dir.path),
        )
        .await;
    assert_error(&bad, "http:// or https:// URLs only");

    let base = serve_once("text/plain", "404 Not Found", "nope");
    let missing = WebTool::for_local_tests()
        .run(json!({ "action": "fetch", "url": base }), &context(&dir.path))
        .await;
    assert_error(&missing, "HTTP 404");
}

#[test]
fn the_schema_describes_the_action_variants() {
    let schema = WebTool::default().input_schema();
    assert_eq!(schema["type"], "object", "{schema}");
    assert!(schema.get("oneOf").is_none(), "{schema}");
    assert_eq!(
        schema["properties"]["action"]["enum"],
        json!(["fetch", "search"]),
        "{schema}"
    );
}

#[tokio::test]
async fn a_redirect_to_another_site_is_reported_not_followed() {
    let dir = TempDir::new("web-redirect");
    let inner = serve_once("text/plain", "200 OK", "internal page");
    let moved: &'static str =
        Box::leak(format!("302 Found\r\nLocation: {}/x", inner.replace("127.0.0.1", "localhost")).into_boxed_str());
    let base = serve_once("text/plain", moved, "");
    let result = WebTool::for_local_tests()
        .run(json!({ "action": "fetch", "url": base }), &context(&dir.path))
        .await;
    assert_error(&result, "moved to http://localhost");
}

#[tokio::test]
async fn a_name_in_front_of_the_host_is_refused() {
    let dir = TempDir::new("web-userinfo");
    let result = WebTool::default()
        .run(
            json!({ "action": "fetch", "url": "https://docs.rs@127.0.0.1/x" }),
            &context(&dir.path),
        )
        .await;
    assert_error(&result, "a name in front of its host");
}

#[tokio::test]
async fn fetch_refuses_this_computer_and_the_local_network() {
    let dir = TempDir::new("web-local");
    for url in [
        "http://127.0.0.1:9/",
        "http://localhost:9/",
        "http://[::1]:9/",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.1/admin",
    ] {
        let result = WebTool::default()
            .run(json!({ "action": "fetch", "url": url }), &context(&dir.path))
            .await;
        assert_error(&result, "public internet addresses only");
    }
}
