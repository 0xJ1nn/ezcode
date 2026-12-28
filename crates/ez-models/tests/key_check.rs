//! Asking a provider whether it takes a key.

use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpListener;

use ez_models::{KeyCheck, check_key};
use ez_protocol::ApiFormat;

type Fallible<T = ()> = Result<T, Box<dyn Error>>;

/// Answers every request with the status `answer` gives for it, in lower case.
fn serve(answer: fn(&str) -> u16) -> Fallible<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/v1", listener.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buffer = [0_u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let status = answer(&String::from_utf8_lossy(&buffer[..read]).to_lowercase());
            let head = format!("HTTP/1.1 {status} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            let _ = stream.write_all(head.as_bytes());
        }
    });
    Ok(address)
}

fn check(provider: &str, format: ApiFormat, address: &str) -> Fallible<KeyCheck> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    Ok(runtime.block_on(check_key(provider, format, address, "k-1")))
}

#[test]
fn a_key_works_is_refused_or_cannot_be_told() -> Fallible {
    let strict = serve(|asked| {
        if asked.contains("authorization: bearer k-1") {
            200
        } else {
            401
        }
    })?;
    assert_eq!(check("acme", ApiFormat::Chat, &strict)?, KeyCheck::Works);
    // This provider wants the key in another header, so it finds none.
    assert_eq!(check("acme", ApiFormat::Anthropic, &strict)?, KeyCheck::Refused(401));

    let open = serve(|_| 200)?;
    assert_eq!(check("acme", ApiFormat::Chat, &open)?, KeyCheck::Open);

    let narrow = serve(|_| 403)?;
    let unsure = KeyCheck::Unknown("it answered with HTTP 403".to_owned());
    assert_eq!(check("acme", ApiFormat::Chat, &narrow)?, unsure);
    Ok(())
}

#[test]
fn each_provider_is_asked_in_its_own_way() -> Fallible {
    let anthropic = serve(|asked| {
        let good = asked.contains("x-api-key: k-1") && asked.contains("anthropic-version") && !asked.contains("bearer");
        if good { 200 } else { 401 }
    })?;
    assert_eq!(check("anthropic", ApiFormat::Anthropic, &anthropic)?, KeyCheck::Works);

    let gemini = serve(|asked| {
        let good = asked.starts_with("get /v1/v1beta/models ") && asked.contains("x-goog-api-key: k-1");
        if good { 200 } else { 400 }
    })?;
    assert_eq!(check("google", ApiFormat::Gemini, &gemini)?, KeyCheck::Works);
    let unknown = serve(|_| 400)?;
    assert_eq!(check("google", ApiFormat::Gemini, &unknown)?, KeyCheck::Refused(400));

    // Its list is open to anyone, so it is asked about the key instead.
    let router = serve(|asked| if asked.starts_with("get /v1/key ") { 401 } else { 200 })?;
    assert_eq!(check("openrouter", ApiFormat::Chat, &router)?, KeyCheck::Refused(401));
    Ok(())
}
