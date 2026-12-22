//! The proxy between a command and the network, against a server on this computer.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ez_sandbox::{AskSite, Proxy};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A server that answers every request with what it was sent. Gives back its port.
async fn echo() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await;
    assert!(listener.is_ok());
    let Ok(listener) = listener else { return 0 };
    let port = listener.local_addr().map_or(0, |address| address.port());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = [0_u8; 2048];
            let read = stream.read(&mut buffer).await.unwrap_or(0);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await;
            let _ = stream.write_all(&buffer[..read]).await;
        }
    });
    port
}

/// Answers `allow`, and keeps what it was asked.
fn asker(allow: bool) -> (AskSite, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let ask: AskSite = Arc::new(move |site| {
        if let Ok(mut kept) = kept.lock() {
            kept.push(site);
        }
        Box::pin(async move { allow })
    });
    (ask, asked)
}

async fn send(port: u16, parts: &[&str]) -> String {
    let stream = TcpStream::connect(("127.0.0.1", port)).await;
    assert!(stream.is_ok());
    let Ok(mut stream) = stream else { return String::new() };
    let mut all = Vec::new();
    for part in parts {
        assert!(stream.write_all(part.as_bytes()).await.is_ok());
        let mut buffer = [0_u8; 2048];
        let read = stream.read(&mut buffer).await.unwrap_or(0);
        all.extend_from_slice(&buffer[..read]);
    }
    let _ = stream.read_to_end(&mut all).await;
    String::from_utf8_lossy(&all).into_owned()
}

#[tokio::test]
async fn an_allowed_site_is_reached_and_asked_about_once() {
    let server = echo().await;
    let (ask, asked) = asker(true);
    let proxy = Proxy::start(ask).await;
    assert!(proxy.is_ok());
    let Ok(proxy) = proxy else { return };
    let get = format!("GET http://127.0.0.1:{server}/a HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    let answer = send(proxy.port(), &[&get]).await;
    assert!(
        answer.contains("GET /a HTTP/1.1") && !answer.contains("evil.example"),
        "{answer}"
    );
    let connect = format!("CONNECT 127.0.0.1:{server} HTTP/1.1\r\n\r\n");
    let answer = send(proxy.port(), &[&connect, "through the tunnel"]).await;
    assert!(
        answer.contains("200") && answer.contains("through the tunnel"),
        "{answer}"
    );
    let site = format!("127.0.0.1:{server}");
    assert_eq!(asked.lock().map(|asked| asked.clone()).unwrap_or_default(), [site]);
    assert!(proxy.refused().is_empty());
}

#[tokio::test]
async fn a_refused_site_gets_no_connection() {
    let server = echo().await;
    let (ask, _) = asker(false);
    let Ok(proxy) = Proxy::start(ask).await else { return };
    let connect = format!("CONNECT 127.0.0.1:{server} HTTP/1.1\r\n\r\n");
    let answer = send(proxy.port(), &[&connect]).await;
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert_eq!(proxy.refused(), [format!("127.0.0.1:{server}")]);
}

#[tokio::test]
async fn a_name_that_leads_to_this_computer_is_not_followed() {
    let server = echo().await;
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    let ask: AskSite = Arc::new(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { true })
    });
    let Ok(proxy) = Proxy::start(ask).await else { return };
    let connect = format!("CONNECT localhost:{server} HTTP/1.1\r\n\r\n");
    let answer = send(proxy.port(), &[&connect]).await;
    assert!(answer.starts_with("HTTP/1.1 502"), "{answer}");
    assert_eq!(count.load(Ordering::Relaxed), 1);
}
