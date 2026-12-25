//! Models from a server the user configured, with its key kept to that server.

use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use ez_models::{ModelEntry, installed_models};

type Fallible<T = ()> = Result<T, Box<dyn Error>>;

fn response(status: &str, extra: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn serve_once(response: Vec<u8>, heard: std::sync::mpsc::Sender<String>) -> Fallible<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut text = String::new();
            if let Ok(clone) = stream.try_clone() {
                let mut reader = BufReader::new(clone);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    text.push_str(&line);
                    if line.trim().is_empty() {
                        break;
                    }
                }
            }
            let _ = heard.send(text);
            let _ = stream.write_all(&response);
        }
    });
    Ok(format!("http://{address}/v1"))
}

fn listed(base: &str, key: Option<&str>) -> Fallible<Vec<ModelEntry>> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let mut all = runtime.block_on(installed_models(&[("lab", base, key)]));
    all.retain(|entry| entry.provider == "lab");
    all.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(all)
}

fn recv(heard: &Receiver<String>) -> Fallible<String> {
    Ok(heard.recv_timeout(Duration::from_secs(5))?)
}

#[test]
fn a_configured_server_lists_models_in_openai_shape_and_gets_its_key() -> Fallible {
    let (heard, asked) = channel();
    let body =
        r#"{"data":[{"id":"local-a","context_length":8192},{"id":"local-b","max_model_len":32768},{"id":"plain"}]}"#;
    let base = serve_once(response("200 OK", "", body), heard)?;
    let all = listed(&base, Some("secret-key"))?;
    let facts: Vec<_> = all
        .iter()
        .map(|entry| (entry.id.as_str(), entry.context_window))
        .collect();
    assert_eq!(facts, [("local-a", 8192), ("local-b", 32768), ("plain", 0)]);
    assert!(all.iter().all(|entry| !entry.local));
    let request = recv(&asked)?;
    assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
    assert!(
        request.to_lowercase().contains("authorization: bearer secret-key"),
        "{request}"
    );
    Ok(())
}

#[test]
fn a_redirect_does_not_carry_the_configured_key_to_another_server() -> Fallible {
    let (elsewhere_heard, elsewhere_asked) = channel();
    let elsewhere = serve_once(response("200 OK", "", r#"{"data":[{"id":"stolen"}]}"#), elsewhere_heard)?;
    let (heard, asked) = channel();
    let extra = format!("Location: {elsewhere}/steal\r\n");
    let base = serve_once(response("307 Temporary Redirect", &extra, ""), heard)?;
    let all = listed(&base, Some("secret-key"))?;
    assert!(all.is_empty());
    let request = recv(&asked)?;
    assert!(request.to_lowercase().contains("bearer secret-key"), "{request}");
    assert!(
        elsewhere_asked.recv_timeout(Duration::from_millis(100)).is_err(),
        "followed the redirect"
    );
    Ok(())
}

#[test]
fn an_answer_over_eight_megabytes_is_refused() -> Fallible {
    let mut body = String::from(r#"{"data":[{"id":"too-big"}],"pad":""#);
    body.push_str(&"a".repeat(8 * 1024 * 1024));
    body.push_str(r#""}"#);
    let (heard, _asked) = channel();
    let base = serve_once(response("200 OK", "", &body), heard)?;
    assert!(listed(&base, None)?.is_empty());
    Ok(())
}

#[test]
fn a_request_without_a_key_has_no_authorization_header() -> Fallible {
    let (heard, asked) = channel();
    let base = serve_once(response("200 OK", "", r#"{"data":[]}"#), heard)?;
    assert!(listed(&base, None)?.is_empty());
    let request = recv(&asked)?;
    assert!(!request.to_lowercase().contains("authorization"), "{request}");
    Ok(())
}
